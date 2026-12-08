#[cfg(test)]
mod test;

use std::{
    io::{self, BufRead, Write},
    process::ExitCode,
};

use clap::{Args, Parser, Subcommand, ValueEnum};
use macro_env::Environment;

use crate::core::{BackfillMode, BackfillSummary, Operation, Summary};

#[derive(Debug, Parser)]
#[command(
    name = "source_items",
    about = "Backfill or audit the source_items listing projection"
)]
pub(crate) struct Cli {
    /// Deployment whose primary MacroDB to use.
    #[arg(long)]
    pub(crate) env: Deployment,

    /// Print the final summary as a single JSON document.
    #[arg(long, global = true)]
    pub(crate) json: bool,

    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Preview drift or backfill rows for items that predate the triggers. Safe to rerun.
    Backfill(BackfillArgs),
    /// Count rows that differ from what the inputs imply, in one read-only snapshot.
    Audit,
}

#[derive(Debug, Args)]
pub(crate) struct BackfillArgs {
    /// Run the mutating backfill. The default is a read-only drift preview.
    #[arg(long, conflicts_with = "dry_run")]
    execute: bool,

    /// Explicitly preview current drift without writing. This is also the default.
    #[arg(long)]
    dry_run: bool,

    /// Approve an unattended write when used with --execute.
    #[arg(long)]
    yes: bool,
}

impl Cli {
    pub(crate) fn operation(&self) -> Operation {
        match &self.command {
            Command::Audit => Operation::Audit,
            Command::Backfill(args) if args.execute && !args.dry_run => {
                Operation::Backfill(BackfillMode::Execute)
            }
            Command::Backfill(_) => Operation::Backfill(BackfillMode::DryRun),
        }
    }

    pub(crate) fn needs_confirmation(&self) -> bool {
        match &self.command {
            Command::Audit => false,
            Command::Backfill(args) => args.execute && !args.dry_run && !args.yes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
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

pub(crate) fn confirmation_phrase(environment: Environment) -> Option<&'static str> {
    match environment {
        Environment::Develop => Some("y"),
        Environment::Production => Some("prod backfill"),
        Environment::Local => None,
    }
}

pub(crate) fn confirm(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    environment: Environment,
    host: &str,
    database: &str,
) -> bool {
    let Some(phrase) = confirmation_phrase(environment) else {
        return false;
    };
    if write!(
        diagnostics,
        "Backfill source_items projection in {environment} ({host}/{database})? Type '{phrase}' to proceed: "
    )
    .and_then(|()| diagnostics.flush())
    .is_err()
    {
        return false;
    }

    let mut answer = String::new();
    input.read_line(&mut answer).is_ok_and(|bytes| bytes > 0)
        && answer
            .strip_suffix('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            == Some(phrase)
}

pub(crate) fn write_summary(
    mut output: impl Write,
    json: bool,
    summary: &Summary,
) -> io::Result<()> {
    if json {
        serde_json::to_writer(&mut output, summary)
            .map_err(|error| io::Error::other(error.to_string()))?;
        writeln!(output)?;
    } else {
        match summary {
            Summary::Audit {
                missing_or_wrong,
                extra_or_wrong,
                ..
            } => {
                writeln!(
                    output,
                    "missing_or_wrong={missing_or_wrong} extra_or_wrong={extra_or_wrong}"
                )?;
            }
            Summary::Backfill(BackfillSummary::DryRun {
                missing_or_wrong,
                extra_or_wrong,
                ..
            }) => {
                writeln!(
                    output,
                    "mode=dry-run missing_or_wrong={missing_or_wrong} extra_or_wrong={extra_or_wrong}"
                )?;
            }
            Summary::Backfill(BackfillSummary::Execute { items, readable }) => {
                writeln!(output, "Backfilled {items} item keys.")?;
                if *readable {
                    writeln!(
                        output,
                        "Reads may now trust the table. Run the audit before enabling them."
                    )?;
                }
            }
        }
    }
    output.flush()
}

pub(crate) fn failure_message(summary: &Summary) -> Option<&'static str> {
    match summary {
        Summary::Audit { exact: false, .. } => Some("source_items differs from its inputs"),
        Summary::Backfill(BackfillSummary::Execute {
            readable: false, ..
        }) => Some(
            "maintenance was off or turned on again during the backfill, so reads will \
             not trust the table: install the triggers and run the backfill again",
        ),
        Summary::Audit { exact: true, .. }
        | Summary::Backfill(BackfillSummary::DryRun { .. })
        | Summary::Backfill(BackfillSummary::Execute { readable: true, .. }) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Failed,
    Refused,
}

impl Outcome {
    pub(crate) fn from_summary(summary: &Summary) -> Self {
        match summary {
            Summary::Audit { exact: true, .. }
            | Summary::Backfill(BackfillSummary::DryRun { .. })
            | Summary::Backfill(BackfillSummary::Execute { readable: true, .. }) => Self::Success,
            Summary::Audit { exact: false, .. }
            | Summary::Backfill(BackfillSummary::Execute {
                readable: false, ..
            }) => Self::Failed,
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
