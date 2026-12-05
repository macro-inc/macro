//! An opt-in machine-wide queue for the bring-up's heavy builds. On a box
//! shared by many worktrees, `MACRO_LOCAL_BUILD_WRAPPER` names a program that
//! runs a build once a slot of its kind is free, invoked as
//! `<wrapper> <kind> -- <program> <args...>`. The service build runs as kind
//! `cargo` and the computer image build as kind `nix`. Unset, builds run
//! directly.

use std::process::Command;

#[cfg(test)]
mod test;

/// Names the wrapper. Read from the developer's environment, like
/// `MACRO_LOCAL_TIMINGS`.
const WRAPPER_VAR: &str = "MACRO_LOCAL_BUILD_WRAPPER";

/// The queue a build waits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildKind {
    Cargo,
    Nix,
}

impl BuildKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Nix => "nix",
        }
    }
}

/// A command for `program` that waits for a `kind` slot when a wrapper is set.
pub fn command(kind: BuildKind, program: &str) -> Command {
    command_through(
        macro_env_var::maybe_read_env(WRAPPER_VAR)
            .filter(|wrapper| !wrapper.is_empty())
            .as_deref(),
        kind,
        program,
    )
}

fn command_through(wrapper: Option<&str>, kind: BuildKind, program: &str) -> Command {
    match wrapper {
        Some(wrapper) => {
            let mut cmd = Command::new(wrapper);
            cmd.args([kind.as_str(), "--", program]);
            cmd
        }
        None => Command::new(program),
    }
}
