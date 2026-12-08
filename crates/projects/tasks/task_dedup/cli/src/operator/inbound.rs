//! Operator arguments, confirmation and result rendering.

use std::io::{self, Write};
use std::process::ExitCode;

use clap::ValueEnum;
use macro_env::Environment;
use serde::Serialize;

/// Explicit deployment selection for task dedup operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Deployment {
    /// The local stack on this machine.
    Local,
    /// The development deployment.
    Dev,
    /// The production deployment.
    Prod,
}

impl From<Deployment> for Environment {
    fn from(deployment: Deployment) -> Self {
        match deployment {
            Deployment::Local => Self::Local,
            Deployment::Dev => Self::Develop,
            Deployment::Prod => Self::Production,
        }
    }
}

/// Process outcome after successful argument parsing.
pub(crate) enum Outcome {
    /// The requested operation succeeded.
    Success,
    /// The operation failed or some work could not be completed.
    Failed,
    /// A write was declined or the selected deployment could not be safely targeted.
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

/// Write a single JSON document with a terminating newline.
pub(crate) fn write_json(mut output: impl Write, report: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut output, report)?;
    writeln!(output)
}
