#[cfg(test)]
mod test;

use std::{
    io::{BufRead, Write},
    process::ExitCode,
};

use clap::{Parser, ValueEnum};
use macro_env::Environment;

use crate::core::{Mode, Summary};

#[derive(Debug, Parser)]
#[command(
    name = "backfill_teammate_dms",
    about = "Repair missed teammate direct messages"
)]
pub(crate) struct Cli {
    /// Deployment whose primary MacroDB to use.
    #[arg(long)]
    pub(crate) env: Deployment,

    /// Create missing DMs. By default, only scan rosters and count pairs.
    #[arg(long)]
    execute: bool,

    /// Approve an unattended write when used with --execute.
    #[arg(long)]
    yes: bool,

    /// Print the final summary as a single JSON document.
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
) -> bool {
    if write!(
        diagnostics,
        "Create missing teammate DMs for all team rosters in {environment} ({host}/{database})? Type 'yes' to proceed: "
    )
    .and_then(|()| diagnostics.flush())
    .is_err()
    {
        return false;
    }

    let mut answer = String::new();
    input.read_line(&mut answer).is_ok() && matches!(answer.as_str(), "yes\n" | "yes\r\n")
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
        writeln!(
            output,
            "total mode={} teams_processed={} pairs_considered={} created={} existing={} failed={}",
            summary.mode,
            summary.teams_processed,
            summary.pairs_considered,
            summary.created,
            summary.existing,
            summary.failed
        )?;
    }
    output.flush()?;
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Failed,
    Refused,
}

impl Outcome {
    pub(crate) fn from_summary(summary: &Summary) -> Self {
        if summary.failed == 0 {
            Self::Success
        } else {
            Self::Failed
        }
    }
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
