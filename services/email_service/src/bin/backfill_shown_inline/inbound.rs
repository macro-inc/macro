#[cfg(test)]
mod test;

use std::{
    io::{BufRead, Write},
    num::{NonZeroU16, NonZeroU32},
    process::ExitCode,
};

use clap::{Parser, ValueEnum};
use macro_env::Environment;
use serde::Serialize;
use uuid::Uuid;

/// Largest page; each page reads the message bodies of its pending attachments.
pub(crate) const MAX_BATCH_SIZE: u16 = 1000;

#[derive(Debug, Parser)]
#[command(
    name = "backfill_shown_inline",
    about = "Store whether each email attachment linked to a document is shown inline by its message"
)]
pub(crate) struct Cli {
    /// Deployment whose primary MacroDB to use. `local` reads a loopback DATABASE_URL.
    #[arg(long)]
    pub(crate) env: Deployment,

    /// Store the values. The default is to count the attachments still to fill.
    #[arg(long)]
    execute: bool,

    /// Approve an unattended write when used with --execute.
    #[arg(long, requires = "execute")]
    yes: bool,

    /// Start after this attachment id: the `next_after` of an interrupted run.
    #[arg(long, value_name = "UUID")]
    pub(crate) after: Option<Uuid>,

    /// Attachments per page and per write transaction.
    #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u16).range(1..=i64::from(MAX_BATCH_SIZE)))]
    pub(crate) batch_size: u16,

    /// Stop after this many pages; `next_after` says where to resume.
    #[arg(long, value_name = "PAGES")]
    pub(crate) max_batches: Option<NonZeroU32>,

    /// Print the summary as a single JSON document.
    #[arg(long)]
    pub(crate) json: bool,

    /// Reach the dev or prod primary through a port forward to it on this
    /// loopback port, such as a Session Manager session. The primary's
    /// hostname must resolve to loopback for the run; its certificate is
    /// still verified against that name.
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Mode {
    DryRun,
    Execute,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum Deployment {
    Local,
    Dev,
    Prod,
}

impl From<Deployment> for Environment {
    fn from(value: Deployment) -> Self {
        match value {
            Deployment::Local => Self::Local,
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
    tunnel: Option<&str>,
) -> bool {
    let route = tunnel
        .map(|address| format!(" through {address}"))
        .unwrap_or_default();
    if write!(
        diagnostics,
        "Store shown-inline values for email attachments in {environment} ({host}/{database}{route})? Type 'yes' to proceed: "
    )
    .and_then(|()| diagnostics.flush())
    .is_err()
    {
        return false;
    }

    let mut answer = String::new();
    input.read_line(&mut answer).is_ok() && matches!(answer.as_str(), "yes\n" | "yes\r\n")
}

/// What a run saw and did. `pending` counts linked attachments with a
/// Content-ID and no value; `filled` the ones this run stored; `skipped` the
/// pending ones another transaction held or filled first, which a rerun
/// picks up if they are still empty.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Summary {
    pub(crate) mode: Option<Mode>,
    pub(crate) batches: u32,
    pub(crate) scanned: u64,
    pub(crate) pending: u64,
    pub(crate) filled: u64,
    pub(crate) skipped: u64,
    /// Whether the run reached the last linked attachment.
    pub(crate) complete: bool,
    /// Pass as `--after` to resume an incomplete run.
    pub(crate) next_after: Option<Uuid>,
}

pub(crate) fn write_summary(
    mut output: impl Write,
    json: bool,
    summary: &Summary,
) -> std::io::Result<()> {
    if json {
        serde_json::to_writer(&mut output, summary)?;
        writeln!(output)?;
    } else {
        let Summary {
            mode: _,
            batches,
            scanned,
            pending,
            filled,
            skipped,
            complete,
            next_after,
        } = summary;
        writeln!(
            output,
            "batches={batches} scanned={scanned} pending={pending} filled={filled} skipped={skipped} complete={complete}"
        )?;
        if let Some(next_after) = next_after {
            writeln!(output, "resume with --after {next_after}")?;
        }
    }
    output.flush()
}

#[derive(Debug, PartialEq, Eq)]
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
