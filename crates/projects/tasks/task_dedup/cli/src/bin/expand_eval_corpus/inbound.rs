use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::builder::{OsStringValueParser, TypedValueParser as _};
use clap::{Parser, Subcommand};

use crate::core::{
    FileStore, GenerateOptions, MineOptions, PairOracle, PairVerifier, ProgressEvent, Report,
    generate, mine,
};

#[cfg(test)]
mod test;

/// Process outcome after successful argument parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    /// The requested corpus expansion succeeded.
    Success,
    /// The operation failed due to an I/O, validation, or model error.
    Failed,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = super::COMMAND,
    version,
    about = "Expand the semantic-eval labeled corpus with label-verified task pairs"
)]
pub(super) struct Cli {
    #[command(subcommand)]
    pub(super) command: Command,

    /// Model calls to run concurrently.
    #[arg(long, default_value = "6", global = true)]
    pub(super) concurrency: NonZeroUsize,

    /// Write one JSON summary document to stdout.
    #[arg(long, global = true)]
    pub(super) json: bool,
}

#[derive(Debug, Subcommand)]
pub(super) enum Command {
    /// Synthesize fresh synthetic task pairs for each scenario.
    Generate {
        /// Target pairs per scenario (before verification drops mismatches).
        #[arg(long, default_value = "8")]
        per_scenario: NonZeroUsize,

        /// Output fixture path.
        #[arg(long, value_parser = non_empty_path_parser())]
        out: PathBuf,
    },
    /// Mine committed real-task snapshots for pairs fitting each scenario.
    Mine {
        /// Prod snapshot fixture(s) to mine (repeatable).
        #[arg(long = "prod", required = true, value_parser = non_empty_path_parser())]
        prod: Vec<PathBuf>,

        /// Max pairs to request per scenario.
        #[arg(long, default_value = "8")]
        per_scenario: NonZeroUsize,

        /// Output fixture path (pairs only).
        #[arg(long, value_parser = non_empty_path_parser())]
        out: PathBuf,
    },
}

fn non_empty_path_parser() -> impl clap::builder::TypedValueParser<Value = PathBuf> {
    OsStringValueParser::new().try_map(|value| {
        if value.is_empty() {
            Err("path must not be empty")
        } else {
            Ok(PathBuf::from(value))
        }
    })
}

impl Cli {
    pub(super) fn validate(&self) -> anyhow::Result<()> {
        if self.json {
            let out = match &self.command {
                Command::Generate { out, .. } | Command::Mine { out, .. } => out,
            };
            anyhow::ensure!(
                out.to_str().is_some(),
                "--json requires a UTF-8 output path",
            );
        }
        Ok(())
    }
}

/// Runs the parsed command with explicit ports and output streams.
pub(super) async fn execute(
    cli: Cli,
    oracle: &impl PairOracle,
    verifier: &impl PairVerifier,
    store: &impl FileStore,
    stdout: impl Write,
    mut stderr: impl Write,
) -> Outcome {
    match run(cli, oracle, verifier, store, stdout, &mut stderr).await {
        Ok(()) => Outcome::Success,
        Err(error) => {
            let _ = writeln!(stderr, "Corpus expansion failed: {error}");
            Outcome::Failed
        }
    }
}

async fn run(
    cli: Cli,
    oracle: &impl PairOracle,
    verifier: &impl PairVerifier,
    store: &impl FileStore,
    stdout: impl Write,
    stderr: &mut impl Write,
) -> anyhow::Result<()> {
    cli.validate()?;

    let report = match cli.command {
        Command::Generate { per_scenario, out } => {
            generate(
                oracle,
                verifier,
                store,
                GenerateOptions {
                    concurrency: cli.concurrency,
                    per_scenario,
                    out,
                },
                |event| write_progress(stderr, event),
            )
            .await?
        }
        Command::Mine {
            prod,
            per_scenario,
            out,
        } => {
            mine(
                oracle,
                verifier,
                store,
                MineOptions {
                    concurrency: cli.concurrency,
                    prod_paths: prod,
                    per_scenario,
                    out,
                },
                |event| write_progress(stderr, event),
            )
            .await?
        }
    };

    write_report(stdout, cli.json, &report)?;
    Ok(())
}

fn write_progress(stderr: &mut impl Write, event: ProgressEvent) {
    match event {
        ProgressEvent::GenerateProposed { scenario, count } => {
            tracing::debug!(
                scenario = scenario.label(),
                count,
                "proposed synthetic pairs"
            );
            let _ = writeln!(stderr, "[generate] {}: proposed {count}", scenario.label());
        }
        ProgressEvent::GenerateVerified { scenario, kept } => {
            tracing::debug!(
                scenario = scenario.label(),
                kept,
                "verified synthetic pairs"
            );
            let _ = writeln!(
                stderr,
                "[generate] {}: kept {kept} after verification",
                scenario.label()
            );
        }
        ProgressEvent::MineLoaded { tasks } => {
            tracing::debug!(tasks, "loaded real-task snapshots");
            let _ = writeln!(stderr, "[mine] loaded {tasks} real tasks");
        }
        ProgressEvent::MineProposed { scenario, count } => {
            tracing::debug!(scenario = scenario.label(), count, "proposed mined pairs");
            let _ = writeln!(stderr, "[mine] {}: proposed {count}", scenario.label());
        }
        ProgressEvent::MineVerified { kept } => {
            tracing::debug!(kept, "verified mined pairs");
            let _ = writeln!(stderr, "[mine] kept {kept} verified pairs");
        }
    }
}

/// Renders the final summary to stdout (human-readable or single-line JSON).
pub(super) fn write_report(mut output: impl Write, json: bool, report: &Report) -> io::Result<()> {
    if json {
        serde_json::to_writer(&mut output, report)?;
        return writeln!(output);
    }

    match report {
        Report::Generate {
            out, tasks, pairs, ..
        } => writeln!(
            output,
            "Wrote {tasks} task(s), {pairs} pair(s) to {}",
            out.display()
        ),
        Report::Mine {
            out,
            loaded_tasks,
            pairs,
            ..
        } => writeln!(
            output,
            "Wrote {pairs} verified pair(s) from {loaded_tasks} task(s) to {}",
            out.display()
        ),
    }
}
