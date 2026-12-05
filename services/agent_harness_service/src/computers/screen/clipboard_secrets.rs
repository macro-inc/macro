//! Whether a vault secret is on an agent computer's clipboard: the guest
//! marks it, the relay drops the clipboard meanwhile. The teammate's secrets
//! capability (`packages/teammate/behavior/capabilities/secrets/clipboard.ts`)
//! writes a mark under the agent's `state/shared/clipboard-secrets` before a
//! copied secret goes on the clipboard, holding when its time is up in Unix
//! seconds (the 20 s limit plus a margin for late checks, whatever the
//! value's own hold). The guest daemon answers `clipboard.check` from those
//! marks (`tooling/teammates_admin/src/guest/agent_home/clipboard.rs`): a mark
//! counts until then by the guest's clock, however soon the value went (the
//! VNC server reads a new clipboard at once, which can be its one paste) and
//! whether or not its shell still runs (it is frozen while a person drives).
//! A mark that isn't a number counts.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use hosted_runtimes_core::guest::command::{GuestCommands as _, SharedGuestCommands};
use hosted_runtimes_core::ids::ComputerId;
use std::sync::Arc;
use teammate_guest_protocol::command::{
    ClipboardCommand, ClipboardOutcome, GuestCommand, GuestOutcome,
};
use teammate_guest_protocol::frame::Envelope;

#[cfg(test)]
mod test;

/// How long the check may take; the clipboard waits that long at most.
const CHECK_DEADLINE: Duration = Duration::from_secs(3);

/// What the guest's clipboard holds, as far as the relay may tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum ClipboardState {
    /// No vault secret: the driver may have it.
    Clear,
    /// A vault secret is on it.
    Secret,
    /// The guest couldn't be asked: treated as a secret.
    Unknown,
}

/// Asks a computer whether a vault secret is on its clipboard. Object-safe
/// (`Arc<dyn ClipboardSecrets>`), hence the boxed future.
pub trait ClipboardSecrets: Send + Sync + 'static {
    /// The clipboard of `computer` now.
    fn state(
        &self,
        computer: ComputerId,
    ) -> Pin<Box<dyn Future<Output = ClipboardState> + Send + '_>>;
}

/// The guest's marks, through its daemon's `clipboard.check`.
pub struct GuestClipboardSecrets {
    commands: SharedGuestCommands,
}

impl GuestClipboardSecrets {
    /// Ask guests through `commands`.
    pub fn new(commands: SharedGuestCommands) -> Self {
        Self { commands }
    }
}

impl ClipboardSecrets for GuestClipboardSecrets {
    fn state(
        &self,
        computer: ComputerId,
    ) -> Pin<Box<dyn Future<Output = ClipboardState> + Send + '_>> {
        Box::pin(check(&self.commands, computer))
    }
}

async fn check(commands: &SharedGuestCommands, computer: ComputerId) -> ClipboardState {
    let envelope = Envelope {
        id: uuid::Uuid::now_v7(),
        traceparent: None,
        deadline_ms: u64::try_from(CHECK_DEADLINE.as_millis()).unwrap_or(u64::MAX),
        command: GuestCommand::Clipboard(ClipboardCommand::Check {}),
    };
    let (progress, _) = tokio::sync::mpsc::unbounded_channel();
    match commands.send(computer, envelope, progress).await {
        Ok(GuestOutcome::Clipboard(ClipboardOutcome::Clear {})) => ClipboardState::Clear,
        Ok(GuestOutcome::Clipboard(ClipboardOutcome::Secret {})) => ClipboardState::Secret,
        Ok(GuestOutcome::Clipboard(ClipboardOutcome::Failed {})) => {
            tracing::warn!("the guest could not read its clipboard's marks");
            ClipboardState::Unknown
        }
        Ok(_) => {
            tracing::warn!("the guest answered a clipboard check with another area's outcome");
            ClipboardState::Unknown
        }
        Err(error) => {
            tracing::warn!(error = ?error, "checking the guest's clipboard failed");
            ClipboardState::Unknown
        }
    }
}

/// A guest with no secret on its clipboard: for tests of the rest of the relay.
#[cfg(test)]
pub(crate) struct ClearClipboard;

#[cfg(test)]
impl ClipboardSecrets for ClearClipboard {
    fn state(
        &self,
        _computer: ComputerId,
    ) -> Pin<Box<dyn Future<Output = ClipboardState> + Send + '_>> {
        Box::pin(async { ClipboardState::Clear })
    }
}
