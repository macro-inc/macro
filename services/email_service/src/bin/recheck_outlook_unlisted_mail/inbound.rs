#[cfg(test)]
mod test;

use std::{
    collections::BTreeMap,
    io::{BufRead, Write},
    num::NonZeroU16,
    process::ExitCode,
};

use clap::{Parser, ValueEnum};
use email_core::mailbox::unlisted_recheck::{LinkOutcome, RecheckCounts, RecheckMode};
use macro_env::Environment;
use serde::Serialize;
use uuid::Uuid;

/// Most mailboxes rechecked at once. Each holds one batch in the workers'
/// import queue at a time.
pub(crate) const MAX_CONCURRENCY: u8 = 10;
/// Largest batch: messages a mailbox has queued at once.
pub(crate) const MAX_BATCH_SIZE: u16 = 1000;

#[derive(Debug, Parser)]
#[command(
    name = "recheck_outlook_unlisted_mail",
    about = "Read again the Outlook mail stored in folders the folder catalog does not list, so mail deleted for good leaves Macro"
)]
pub(crate) struct Cli {
    /// Deployment whose primary MacroDB to use. `local` reads a loopback DATABASE_URL.
    #[arg(long)]
    pub(crate) env: Deployment,

    /// Outlook link to visit, in order (repeatable or comma-separated).
    #[arg(
        long = "link-id",
        value_name = "UUID",
        value_delimiter = ',',
        required_unless_present = "all_links",
        conflicts_with = "all_links"
    )]
    pub(crate) link_ids: Vec<Uuid>,

    /// Visit every Outlook link, oldest connection first.
    #[arg(long)]
    pub(crate) all_links: bool,

    /// Mailboxes rechecked at once.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=i64::from(MAX_CONCURRENCY)))]
    pub(crate) concurrency: u8,

    /// Messages a mailbox has queued at once; the next batch waits for it.
    #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u16).range(1..=i64::from(MAX_BATCH_SIZE)))]
    pub(crate) batch_size: u16,

    /// Queue the messages for the workers to read. The default is to count
    /// them on a read-only connection.
    #[arg(long)]
    execute: bool,

    /// Approve an unattended run when used with --execute.
    #[arg(long, requires = "execute")]
    yes: bool,

    /// Print the report as a single JSON document.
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
    pub(crate) fn mode(&self) -> RecheckMode {
        if self.execute {
            RecheckMode::Apply
        } else {
            RecheckMode::Verify
        }
    }

    pub(crate) fn needs_confirmation(&self) -> bool {
        self.execute && !self.yes
    }

    /// The links asked for, or `None` for every Outlook link.
    pub(crate) fn requested_links(&self) -> Option<Vec<Uuid>> {
        (!self.all_links).then(|| self.link_ids.clone())
    }

    fn selection(&self) -> String {
        if self.all_links {
            "every Outlook link".to_owned()
        } else {
            match self.link_ids.as_slice() {
                [link] => format!("link {link}"),
                links => format!("{} links", links.len()),
            }
        }
    }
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

/// Where a run connects, as the confirmation shows it.
pub(crate) struct Destination<'a> {
    pub(crate) environment: Environment,
    pub(crate) host: &'a str,
    pub(crate) database: &'a str,
    pub(crate) tunnel: Option<&'a str>,
}

pub(crate) fn confirm(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    destination: &Destination<'_>,
    cli: &Cli,
) -> bool {
    let Destination {
        environment,
        host,
        database,
        tunnel,
    } = destination;
    let route = tunnel
        .map(|address| format!(" through {address}"))
        .unwrap_or_default();
    if write!(
        diagnostics,
        "Queue Outlook mail in unlisted folders for another read, {selection}, {concurrency} at a time, in {environment} ({host}/{database}{route})? Type 'yes' to proceed: ",
        selection = cli.selection(),
        concurrency = cli.concurrency,
    )
    .and_then(|()| diagnostics.flush())
    .is_err()
    {
        return false;
    }

    let mut answer = String::new();
    input.read_line(&mut answer).is_ok() && matches!(answer.as_str(), "yes\n" | "yes\r\n")
}

/// Messages by what the run found, summed over the links it visited.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Totals {
    /// Candidates in a recorded Recoverable Items folder.
    recoverable: i64,
    /// Candidates in any other folder the catalog does not list.
    other: i64,
    batches: i64,
    queued: i64,
    /// Marked gone: deleted for good, or not found.
    settled: i64,
    /// Still in the mailbox, stored again in the folder Graph reports.
    found: i64,
    /// Given up on by the workers after repeated failures; a rerun reads them again.
    abandoned: i64,
}

impl From<RecheckCounts> for Totals {
    fn from(counts: RecheckCounts) -> Self {
        let RecheckCounts {
            recoverable,
            other,
            batches,
            queued,
            settled,
            found,
            abandoned,
        } = counts;
        Self {
            recoverable,
            other,
            batches,
            queued,
            settled,
            found,
            abandoned,
        }
    }
}

/// What a run saw and did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) mode: RecheckMode,
    /// Links by outcome name.
    pub(crate) outcomes: BTreeMap<&'static str, usize>,
    pub(crate) counts: RecheckCounts,
    /// Links the run could not visit or finish; rerun them with --link-id.
    pub(crate) failed: Vec<Uuid>,
}

#[derive(Serialize)]
struct ReportJson<'a> {
    mode: &'static str,
    links: usize,
    outcomes: &'a BTreeMap<&'static str, usize>,
    totals: Totals,
    failed: &'a [Uuid],
}

impl Report {
    pub(crate) fn new(mode: RecheckMode) -> Self {
        Self {
            mode,
            outcomes: BTreeMap::new(),
            counts: RecheckCounts::default(),
            failed: Vec::new(),
        }
    }

    pub(crate) fn add(&mut self, outcome: LinkOutcome, counts: &RecheckCounts) {
        *self.outcomes.entry(outcome.into()).or_default() += 1;
        self.counts.add(counts);
    }

    pub(crate) fn fail(&mut self, link_id: Uuid) {
        *self.outcomes.entry("failed").or_default() += 1;
        self.failed.push(link_id);
    }

    /// Interrupted and changed links count as visited: their link changed
    /// under the run, and a rerun takes them up once it is active again.
    pub(crate) fn outcome(&self) -> Outcome {
        if self.failed.is_empty() {
            Outcome::Success
        } else {
            Outcome::Failed
        }
    }

    fn json(&self) -> ReportJson<'_> {
        ReportJson {
            mode: match self.mode {
                RecheckMode::Apply => "execute",
                RecheckMode::Verify => "dry-run",
            },
            links: self.outcomes.values().sum(),
            outcomes: &self.outcomes,
            totals: self.counts.into(),
            failed: &self.failed,
        }
    }
}

pub(crate) fn write_report(
    mut output: impl Write,
    json: bool,
    report: &Report,
) -> std::io::Result<()> {
    let report = report.json();
    if json {
        serde_json::to_writer(&mut output, &report)?;
        writeln!(output)?;
        return output.flush();
    }
    let ReportJson {
        mode,
        links,
        outcomes,
        totals,
        failed,
    } = report;
    let outcomes = outcomes
        .iter()
        .map(|(outcome, count)| format!("{outcome}={count}"))
        .collect::<Vec<_>>()
        .join(" ");
    let Totals {
        recoverable,
        other,
        batches,
        queued,
        settled,
        found,
        abandoned,
    } = totals;
    writeln!(output, "mode={mode} links={links} {outcomes}")?;
    writeln!(
        output,
        "recoverable={recoverable} other={other} batches={batches} queued={queued} settled={settled} found={found} abandoned={abandoned}"
    )?;
    if !failed.is_empty() {
        let failed = failed
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        writeln!(output, "rerun the failed links with --link-id {failed}")?;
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
