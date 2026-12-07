//! `home.rebuild`: switch the teammate's Home Manager configuration again,
//! by running the image's own rebuild (`macro-home-rebuild.service`,
//! `files/home-rebuild`: as the teammate, in the agent's sandbox, under its
//! lock) once more. That script switches only when the status says the
//! newest generation is not active (`needs-switch`, `switch-failed`), and
//! writes `active` or `switch-failed`; it does nothing without the brain's
//! `home/flake.nix`. The outcome is read from the status around the run.

use std::process::Stdio;

use teammate_guest_protocol::command::HomeOutcome;

use super::{AgentHomeConfig, open_beneath, open_home, read_small};

/// The most of the status read.
const MAX_STATUS_BYTES: u64 = 64;

/// The image's rebuild unit.
pub(crate) trait HomeManagerUnit: Send + Sync + 'static {
    /// Whether it is running now (the boot's rebuild, after an image update).
    fn running(&self) -> bool;
    /// Run it again to its end; whether it succeeded.
    fn rebuild(&self) -> bool;
}

/// The rebuild unit through `systemctl`.
pub(crate) struct SystemctlHomeManager(pub String);

impl HomeManagerUnit for SystemctlHomeManager {
    fn running(&self) -> bool {
        std::process::Command::new("systemctl")
            .args(["show", "--property=ActiveState", "--value", &self.0])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "activating")
    }

    fn rebuild(&self) -> bool {
        // A oneshot: `restart` returns once it has run, whatever it did last.
        std::process::Command::new("systemctl")
            .args(["restart", &self.0])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
}

/// The status word (`none`, `active`, `needs-switch`, `switch-failed`), or
/// none when there is no status yet or it is not a regular file. At most
/// [`MAX_STATUS_BYTES`], through no symlink: the agent can write it. The
/// hello reads it too.
pub(crate) fn status(config: &AgentHomeConfig) -> std::io::Result<Option<String>> {
    let (Some(directory), Some(name)) = (
        config.home_status.parent(),
        config
            .home_status
            .file_name()
            .and_then(|name| name.to_str()),
    ) else {
        return Ok(None);
    };
    let directory = match open_home(config).and_then(|home| open_beneath(&home, directory)) {
        Ok(directory) => directory,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(read_small(&directory, name, MAX_STATUS_BYTES)?
        .map(|word| String::from_utf8_lossy(&word).trim().to_owned()))
}

pub(super) fn rebuild(config: &AgentHomeConfig, unit: &dyn HomeManagerUnit) -> HomeOutcome {
    let span = tracing::Span::current();
    let before = match status(config) {
        Ok(before) => before,
        Err(error) => {
            tracing::error!(error = %error, "the Home Manager status could not be read");
            return HomeOutcome::Failed {};
        }
    };
    span.record("status_before", before.as_deref().unwrap_or("absent"));
    match before.as_deref() {
        None | Some("none") => return HomeOutcome::NoConfiguration {},
        Some("active") => return HomeOutcome::Current {},
        Some("needs-switch" | "switch-failed") => {}
        Some(_) => {
            tracing::warn!("the Home Manager status is not one the guest knows");
            return HomeOutcome::Failed {};
        }
    }
    if unit.running() {
        return HomeOutcome::Busy {};
    }
    let succeeded = unit.rebuild();
    let after = status(config).ok().flatten();
    span.record("status_after", after.as_deref().unwrap_or("absent"));
    match (succeeded, after.as_deref()) {
        (_, Some("active")) => HomeOutcome::Rebuilt {},
        // It ran to its end without switching: no `home/flake.nix`.
        (true, _) => HomeOutcome::NoConfiguration {},
        (false, _) => HomeOutcome::Failed {},
    }
}
