//! Inbound CLI boundary: root clap parser, boundary value parsers, confirmation prompts, and exit codes.

#[cfg(test)]
mod test;

use std::io::{BufRead, Write};
use std::process::ExitCode;

use clap::Parser;
use macro_user_id::email::EmailStr;
use macro_user_id::user_id::MacroUserIdStr;

use crate::entity::EntityCommand;

/// The Seed CLI for populating a local Macro stack with seed data.
#[derive(Debug, Parser)]
#[command(name = "seed_cli", about = "Seed CLI to populate Macro with seed data")]
pub struct Cli {
    /// Approve database or mailbox mutations without prompting (for scripts and local e2e).
    #[arg(long, global = true)]
    pub yes: bool,

    /// The entity and action to perform.
    #[command(subcommand)]
    pub command: EntityCommand,
}

/// Process exit outcome mapped to standard exit codes.
///
/// Clap handles usage/parse errors (exit code 2) and `--help`/`--version` (exit code 0)
/// before `Outcome` is constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Command completed successfully (exit code 0).
    Success,
    /// Operational or runtime failure (exit code 1).
    Failed,
    /// Safety guardrail or confirmation refusal before mutating targets (exit code 3).
    Refused,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}

/// Parse a `MacroUserIdStr` at the clap boundary without leaking memory.
pub fn parse_macro_user_id(value: &str) -> Result<MacroUserIdStr<'static>, String> {
    MacroUserIdStr::try_from(value.to_owned()).map_err(|_| {
        format!("invalid Macro user ID {value:?} (expected e.g. macro|alice@example.com)")
    })
}

/// Parse an `EmailStr` at the clap boundary.
pub fn parse_email(value: &str) -> Result<EmailStr<'static>, String> {
    EmailStr::try_from(value.to_owned()).map_err(|_| format!("invalid email address {value:?}"))
}

/// Parse a positive `usize` (>= 1) at the clap boundary.
pub fn parse_positive_usize(value: &str) -> Result<usize, String> {
    let parsed = value
        .parse::<usize>()
        .map_err(|err| format!("invalid positive integer {value:?}: {err}"))?;
    if parsed == 0 {
        return Err("value must be at least 1".to_owned());
    }
    Ok(parsed)
}

/// Prompt interactively on `diagnostics` (stderr) before mutating a target.
///
/// Fails closed when non-interactive (unless `approved` via `--yes`), on EOF,
/// on any non-affirmative response, or on I/O error.
pub fn confirm_mutation(
    approved: bool,
    interactive: bool,
    input: &mut impl BufRead,
    diagnostics: &mut impl Write,
    action: &str,
    target: &str,
) -> bool {
    if approved {
        return true;
    }
    if !interactive {
        let _ = writeln!(
            diagnostics,
            "Refused {action} against {target}: non-interactive session requires --yes"
        );
        return false;
    }

    if write!(
        diagnostics,
        "Confirm {action} against {target}? Type 'yes' to proceed: "
    )
    .and_then(|()| diagnostics.flush())
    .is_err()
    {
        return false;
    }

    let mut answer = String::new();
    match input.read_line(&mut answer) {
        Ok(0) | Err(_) => {
            let _ = writeln!(diagnostics, "\nRefused: confirmation EOF or read error");
            false
        }
        Ok(_) => {
            let accepted = answer.ends_with('\n')
                && matches!(answer.trim().to_ascii_lowercase().as_str(), "yes" | "y");
            if !accepted {
                let _ = writeln!(diagnostics, "Refused: confirmation was not received");
            }
            accepted
        }
    }
}
