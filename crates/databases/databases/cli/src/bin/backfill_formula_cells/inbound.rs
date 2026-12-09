#[cfg(test)]
mod test;

use std::{
    io::{BufRead, Write},
    process::ExitCode,
};

use clap::{Parser, ValueEnum};
use databases_core::models::{DatabaseId, TableId};
use macro_env::Environment;
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(about = "Store the cells of formula columns created before they were stored")]
pub(crate) struct Cli {
    /// Deployment whose primary MacroDB to use.
    #[arg(long)]
    pub(crate) env: Deployment,

    /// Backfill formula cells. The default is to preview matching tables.
    #[arg(long, conflicts_with = "dry_run")]
    execute: bool,

    /// Explicitly preview matching tables. This is also the default.
    #[arg(long)]
    dry_run: bool,

    /// Approve an unattended write when used with --execute.
    #[arg(long)]
    yes: bool,

    /// Print the summary as a single JSON document.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn mode(&self) -> Mode {
        if self.execute && !self.dry_run {
            Mode::Execute
        } else {
            Mode::DryRun
        }
    }

    pub(crate) fn needs_confirmation(&self) -> bool {
        self.mode() == Mode::Execute && !self.yes
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    DryRun,
    Execute,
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
        "Backfill stored formula cells in {environment} ({host}/{database})? Type 'yes' to proceed: "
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
pub(crate) struct FormulaTable {
    database_id: DatabaseId,
    table_id: TableId,
}

impl From<(DatabaseId, TableId)> for FormulaTable {
    fn from((database_id, table_id): (DatabaseId, TableId)) -> Self {
        Self {
            database_id,
            table_id,
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub(crate) enum Summary {
    DryRun {
        tables: Vec<FormulaTable>,
    },
    Execute {
        table_count: usize,
        changed: usize,
        unchanged: usize,
        failed: usize,
    },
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
            Summary::DryRun { tables } => {
                writeln!(output, "tables with a formula column: {}", tables.len())?;
                for table in tables {
                    writeln!(
                        output,
                        "database={} table={}",
                        table.database_id, table.table_id
                    )?;
                }
            }
            Summary::Execute {
                table_count,
                changed,
                unchanged,
                failed,
            } => {
                writeln!(output, "tables with a formula column: {table_count}")?;
                writeln!(
                    output,
                    "total changed={changed} unchanged={unchanged} failed={failed}"
                )?;
            }
        }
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
        match summary {
            Summary::Execute { failed, .. } if *failed > 0 => Self::Failed,
            Summary::DryRun { .. } | Summary::Execute { .. } => Self::Success,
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
