#[cfg(test)]
mod test;

use std::{
    io::{BufRead, Write},
    num::{NonZeroU16, NonZeroU32},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Parser, ValueEnum};
use serde::Serialize;
use uuid::Uuid;

use crate::core::{ApplySummary, DryRunSummary};

/// Largest page and write transaction.
pub(crate) const MAX_BATCH_SIZE: u16 = 1000;

#[derive(Debug, Parser)]
#[command(
    name = "crm_reresolve_company_names",
    about = "Re-resolve automatic CRM company names from each company's website, or store a reviewed plan of them"
)]
pub(crate) struct Cli {
    /// Deployment whose MacroDB to use. A dry run reads its read replica; --execute writes its primary.
    #[arg(long, value_enum)]
    pub(crate) env: Deployment,

    /// Store the new names, and clear the cleared ones, of the given plan
    /// files. The default is a dry run that writes one new plan file and
    /// stores nothing.
    #[arg(long)]
    execute: bool,

    /// Approve an unattended write when used with --execute.
    #[arg(long, requires = "execute")]
    yes: bool,

    /// Dry run: the plan file to create, mode 0600 and outside any git
    /// checkout. --execute: the plan files to store, repeated as needed.
    #[arg(long = "plan", value_name = "FILE", required = true)]
    pub(crate) plans: Vec<PathBuf>,

    /// Start after this directory id: the `nextAfter` of an incomplete dry run.
    #[arg(long, value_name = "UUID", conflicts_with = "execute")]
    pub(crate) after: Option<Uuid>,

    /// Directory rows per page, and plan rows per write transaction.
    #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u16).range(1..=i64::from(MAX_BATCH_SIZE)))]
    pub(crate) batch_size: u16,

    /// Stop a dry run after this many pages; `nextAfter` says where to resume.
    #[arg(long, value_name = "PAGES", conflicts_with = "execute")]
    pub(crate) max_batches: Option<NonZeroU32>,

    /// Websites fetched at once.
    #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u16).range(1..=32), conflicts_with = "execute")]
    pub(crate) concurrency: u16,

    /// Most website fetches started per second.
    #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u16).range(1..=50), conflicts_with = "execute")]
    pub(crate) rate: u16,

    /// Changes shown in the report, as masked shapes.
    #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u16).range(0..=500), conflicts_with = "execute")]
    pub(crate) sample: u16,

    /// Print the summary as a single JSON document.
    #[arg(long)]
    pub(crate) json: bool,

    /// Reach the database through a port forward on this loopback port, such
    /// as a Session Manager session. The database's hostname must resolve to
    /// loopback for the run; its certificate is still verified against it.
    #[arg(long, value_name = "PORT")]
    pub(crate) tunnel_port: Option<NonZeroU16>,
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
        self.mode() == Mode::Execute && !self.yes
    }

    /// Why the arguments can't run, beyond what clap checks.
    pub(crate) fn refusal(&self) -> Option<&'static str> {
        (self.mode() == Mode::DryRun && self.plans.len() != 1)
            .then_some("a dry run writes exactly one --plan file")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Mode {
    DryRun,
    Execute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Deployment {
    Dev,
    Prod,
}

impl Deployment {
    /// The RDS instance, and the Secrets Manager secret that holds its URL.
    pub(crate) fn instance(self) -> &'static str {
        match self {
            Self::Dev => "macro-db-dev",
            Self::Prod => "macro-db-prod",
        }
    }
}

pub(crate) fn confirm(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    renames: usize,
    clears: usize,
    host: &str,
    tunnel: Option<&str>,
) -> bool {
    let route = tunnel
        .map(|address| format!(" through {address}"))
        .unwrap_or_default();
    if write!(
        diagnostics,
        "Rename {renames} and clear {clears} company names in {host}{route}? Type 'yes' to proceed: "
    )
    .and_then(|()| diagnostics.flush())
    .is_err()
    {
        return false;
    }

    let mut answer = String::new();
    input.read_line(&mut answer).is_ok() && matches!(answer.as_str(), "yes\n" | "yes\r\n")
}

#[derive(Debug, Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub(crate) enum Report<'a> {
    DryRun(&'a DryRunSummary),
    Execute(&'a ApplySummary),
}

pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &Report<'_>,
) -> std::io::Result<()> {
    if json {
        serde_json::to_writer(&mut output, report)?;
        writeln!(output)?;
        return output.flush();
    }
    match report {
        Report::DryRun(summary) => {
            let DryRunSummary {
                batches,
                selected,
                fetch_failed,
                no_name,
                unchanged,
                would_change,
                would_clear,
                would_clear_after_fetch_failed,
                kinds,
                sample,
                complete,
                next_after,
            } = summary;
            writeln!(
                output,
                "mode=dry-run batches={batches} selected={selected} fetch_failed={fetch_failed} no_name={no_name} unchanged={unchanged} would_change={would_change} would_clear={would_clear} would_clear_after_fetch_failed={would_clear_after_fetch_failed} complete={complete}"
            )?;
            for (kind, count) in kinds {
                writeln!(output, "  {}: {count}", <&str>::from(*kind))?;
            }
            for change in sample {
                writeln!(
                    output,
                    "  sample ({}): {} -> {}",
                    <&str>::from(change.kind),
                    change.old,
                    change.new.as_deref().unwrap_or("(cleared)")
                )?;
            }
            if let Some(next_after) = next_after {
                writeln!(
                    output,
                    "resume with --after {next_after} and a new --plan file"
                )?;
            }
        }
        Report::Execute(summary) => {
            let ApplySummary {
                planned,
                renamed,
                cleared,
                skipped,
                batches,
                complete,
            } = summary;
            writeln!(
                output,
                "mode=execute batches={batches} planned={planned} renamed={renamed} cleared={cleared} skipped={skipped} complete={complete}"
            )?;
        }
    }
    output.flush()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Failed,
    Refused,
    Interrupted,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Refused => Self::from(3),
            Outcome::Interrupted => Self::from(130),
        }
    }
}
