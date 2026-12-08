//! What every subcommand shares: the environment it acts on (`--env`, never
//! defaulted), how it prints (`--json`), and how it fails (a typed
//! [`Exit`] code a script can branch on).

#[cfg(test)]
mod test;

use std::io::Write;

use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use service_urls::macro_env::Environment;
use teammates_control_core::AdminError;

/// The environment a command acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Env {
    /// A local stack.
    Local,
    /// Development.
    Dev,
    /// Production.
    Prod,
}

impl From<Env> for Environment {
    fn from(env: Env) -> Self {
        match env {
            Env::Local => Self::Local,
            Env::Dev => Self::Develop,
            Env::Prod => Self::Production,
        }
    }
}

/// How a run prints and where it acts.
#[derive(Debug, Clone, Copy)]
pub struct Context {
    /// The environment.
    pub env: Environment,
    /// Print the outcome as JSON, for scripts, instead of a table.
    pub json: bool,
}

impl Context {
    /// Print `value` as JSON, or as the lines `human` gives.
    pub fn print<Value: Serialize>(
        &self,
        value: &Value,
        human: impl FnOnce(&Value) -> String,
    ) -> Result<(), Failure> {
        self.write_result(std::io::stdout().lock(), value, human)
    }

    fn write_result<Value: Serialize>(
        &self,
        mut output: impl Write,
        value: &Value,
        human: impl FnOnce(&Value) -> String,
    ) -> Outcome {
        let text = if self.json {
            serde_json::to_string_pretty(value).map_err(Failure::failed)?
        } else {
            human(value)
        };
        writeln!(output, "{text}").map_err(Failure::failed)
    }
}

/// How a run ended, as its exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Exit {
    /// Done.
    Ok = 0,
    /// Failed for another reason: the CLI, the network or the service.
    Failed = 1,
    /// The command line is wrong (clap's own code).
    Usage = 2,
    /// The command is malformed.
    Invalid = 3,
    /// What it names does not exist.
    NotFound = 4,
    /// What it was decided from changed: read again and retry.
    Conflict = 5,
    /// Well formed but not allowed.
    Refused = 6,
    /// The operator key was not accepted.
    Unauthorized = 7,
    /// The service does not serve it, or a service it needs is down.
    Unavailable = 8,
    /// The area is not built yet.
    NotYet = 9,
    /// The operator did not type the confirmation.
    NotConfirmed = 10,
    /// Something holds it for now: retry shortly.
    Busy = 11,
}

impl Exit {
    /// The process exit code.
    pub fn code(self) -> std::process::ExitCode {
        std::process::ExitCode::from(self as u8)
    }

    /// The exit for the control plane's refusal.
    pub fn of(error: &AdminError) -> Self {
        match error {
            AdminError::Invalid { .. } => Self::Invalid,
            AdminError::Unauthorized => Self::Unauthorized,
            AdminError::NotFound { .. } => Self::NotFound,
            AdminError::Conflict { .. } => Self::Conflict,
            AdminError::Busy { .. } => Self::Busy,
            AdminError::Refused { .. } => Self::Refused,
            AdminError::Unavailable { .. } | AdminError::Upstream { .. } => Self::Unavailable,
            AdminError::NotYet { .. } => Self::NotYet,
            AdminError::Internal => Self::Failed,
        }
    }
}

/// Why a run failed, and its exit.
#[derive(Debug)]
pub struct Failure {
    /// The exit code.
    pub exit: Exit,
    /// What to tell the operator.
    pub report: rootcause::Report,
}

impl Failure {
    /// A failure with `exit`.
    pub fn new(exit: Exit, report: rootcause::Report) -> Self {
        Self { exit, report }
    }

    /// Any other failure.
    pub fn failed(error: impl std::fmt::Display) -> Self {
        Self::new(Exit::Failed, rootcause::report!("{error}"))
    }

    /// The control plane refused the command.
    pub fn admin(error: &AdminError) -> Self {
        Self::new(
            Exit::of(error),
            rootcause::report!("{}: {error}", error.kind()),
        )
    }

    /// The operator did not confirm.
    pub fn not_confirmed() -> Self {
        Self::new(
            Exit::NotConfirmed,
            rootcause::report!("not confirmed: operation was not submitted"),
        )
    }
}

impl From<rootcause::Report> for Failure {
    fn from(report: rootcause::Report) -> Self {
        Self::new(Exit::Failed, report)
    }
}

/// The result of one subcommand.
pub type Outcome = Result<(), Failure>;

/// Parse the Macro user ID shared by the operator commands.
pub(crate) fn parse_user_id(value: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    MacroUserIdStr::try_from(value.to_owned())
        .map_err(|_| "expected a Macro user ID (macro|<email>)")
}
