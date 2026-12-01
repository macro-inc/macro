//! Whether a vault secret is on an agent computer's clipboard: the guest
//! marks it, the relay drops the clipboard meanwhile. The teammate's secrets
//! capability (`packages/teammate/behavior/capabilities/secrets/clipboard.ts`)
//! serves a copied secret from a shell that writes a mark named after its own
//! pid under [`MARKS_DIRECTORY`] before the value goes on the clipboard and
//! removes it once its 20 s (or its one paste) is over. A mark whose process
//! is gone (killed before it could clean up) no longer counts.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::ports::GUEST_USER;
use tokio::io::AsyncReadExt as _;

use super::tunnel::{GuestExec, TunnelError};

#[cfg(test)]
mod test;

/// Where the guest marks a secret on its clipboard, under the agent's home.
const MARKS_DIRECTORY: &str = "agent/state/shared/clipboard-secrets";
/// Prints `held` while a live process holds a mark in `$1`, else `clear`.
const CHECK_SCRIPT: &str = r#"for mark in "$1"/*; do [ -e "$mark" ] || continue; kill -0 "${mark##*/}" 2>/dev/null && { echo held; exit 0; }; done; echo clear"#;
/// How long the check may take; the clipboard waits that long at most.
const CHECK_TIMEOUT: Duration = Duration::from_secs(3);
/// The most the check says.
const MAX_ANSWER_BYTES: u64 = 16;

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

/// The guest's marks, read over the fleet's exec as `macro`.
pub struct GuestClipboardSecrets {
    exec: Arc<dyn GuestExec>,
}

impl GuestClipboardSecrets {
    /// Ask guests through `exec`.
    pub fn new(exec: Arc<dyn GuestExec>) -> Self {
        Self { exec }
    }
}

impl ClipboardSecrets for GuestClipboardSecrets {
    fn state(
        &self,
        computer: ComputerId,
    ) -> Pin<Box<dyn Future<Output = ClipboardState> + Send + '_>> {
        Box::pin(check(self.exec.as_ref(), computer))
    }
}

async fn check(exec: &dyn GuestExec, computer: ComputerId) -> ClipboardState {
    let marks = format!("{}/{MARKS_DIRECTORY}", GUEST_USER.home);
    let argv = ["sh", "-c", CHECK_SCRIPT, "sh", marks.as_str()];
    let asked = tokio::time::timeout(CHECK_TIMEOUT, async {
        let mut process = exec
            .exec(computer, &argv)
            .await
            .map_err(|error: TunnelError| error.to_string())?;
        drop(process.stdin);
        let mut answer = String::new();
        (&mut process.stdout)
            .take(MAX_ANSWER_BYTES)
            .read_to_string(&mut answer)
            .await
            .map_err(|error| error.to_string())?;
        drop(process.stdout);
        let code = process.exit.await?;
        Ok::<_, String>((code, answer))
    })
    .await;
    match asked {
        Ok(Ok((0, answer))) => match answer.trim() {
            "clear" => ClipboardState::Clear,
            "held" => ClipboardState::Secret,
            _ => ClipboardState::Unknown,
        },
        Ok(Ok((code, _))) => {
            tracing::warn!(code, "checking the guest's clipboard failed");
            ClipboardState::Unknown
        }
        Ok(Err(error)) => {
            tracing::warn!(error = %error, "checking the guest's clipboard failed");
            ClipboardState::Unknown
        }
        Err(_) => {
            tracing::warn!("checking the guest's clipboard timed out");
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
