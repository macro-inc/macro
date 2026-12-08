#[cfg(test)]
mod test;

use std::{
    io::{BufRead, Write},
    num::NonZeroUsize,
    process::ExitCode,
};

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use serde::Serialize;

use crate::Mode;

#[derive(Debug, Parser)]
#[command(about = "Initialize missing agent session turn projections")]
pub(crate) struct Cli {
    /// Deployment whose primary MacroDB to use.
    #[arg(long)]
    pub(crate) env: Deployment,

    /// Maximum number of sessions in one pass.
    #[arg(long, default_value = "100")]
    pub(crate) limit: NonZeroUsize,

    /// Write missing projections. By default, preview the number of pending sessions in the batch.
    #[arg(long)]
    execute: bool,

    /// Approve an unattended write when used with --execute.
    #[arg(long)]
    yes: bool,

    /// Print the summary as a single JSON document.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn mode(&self) -> Mode {
        if self.execute {
            Mode::Execute
        } else {
            Mode::DryRun
        }
    }

    pub(crate) fn needs_confirmation(&self) -> bool {
        self.execute && !self.yes
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum Deployment {
    Dev,
    Prod,
}

impl From<Deployment> for Environment {
    fn from(value: Deployment) -> Self {
        match value {
            Deployment::Dev => Self::Develop,
            Deployment::Prod => Self::Production,
        }
    }
}

pub(crate) fn confirm(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    host: &str,
    database: &str,
    limit: NonZeroUsize,
) -> bool {
    if write!(
        diagnostics,
        "Initialize missing turn projections for up to {limit} sessions in {environment} ({host}/{database})? Type 'yes' to proceed: "
    )
    .and_then(|()| diagnostics.flush())
    .is_err()
    {
        return false;
    }

    let mut answer = String::new();
    input.read_line(&mut answer).is_ok() && matches!(answer.as_str(), "yes\n" | "yes\r\n")
}

#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub(crate) enum Summary {
    DryRun { pending: usize },
    Execute { examined: usize, projected: usize },
}

pub(crate) fn write_summary(
    mut output: impl Write,
    json: bool,
    summary: &Summary,
) -> anyhow::Result<()> {
    if json {
        serde_json::to_writer(&mut output, summary)?;
        writeln!(output)?;
    } else {
        match summary {
            Summary::DryRun { pending } => writeln!(output, "mode=dry-run pending={pending}")?,
            Summary::Execute {
                examined,
                projected,
            } => writeln!(output, "examined={examined} projected={projected}")?,
        }
    }
    output.flush()?;
    Ok(())
}

pub(crate) enum Outcome {
    Success,
    Failed,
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
