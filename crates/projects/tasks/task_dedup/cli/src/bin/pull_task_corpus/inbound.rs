use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;

use crate::operator_inbound::{Deployment, write_json};
use anyhow::Context as _;
use clap::Parser;
use document_id::DocumentId;
use serde::Serialize;

#[cfg(test)]
mod test;

#[derive(Debug, Parser)]
#[command(
    name = super::COMMAND,
    version,
    about = "Pull task snapshots into semantic-eval corpus fixtures"
)]
pub(super) struct Cli {
    /// Source deployment.
    #[arg(long, value_enum)]
    pub(super) env: Deployment,

    /// Target size for each set in recency mode.
    #[arg(long, default_value_t = 100)]
    pub(super) limit_per_set: usize,

    /// Maximum recent tasks to scan before filtering.
    #[arg(long, default_value_t = 350, value_parser = clap::value_parser!(i64).range(0..))]
    pub(super) max_candidates: i64,

    /// Skip tasks whose trimmed title is shorter than this.
    #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(i32).range(0..))]
    pub(super) min_title_chars: i32,

    /// Number of tasks to fetch and screen concurrently.
    #[arg(long, default_value = "6")]
    pub(super) concurrency: NonZeroUsize,

    /// Pull an explicitly vetted document ID, skipping the sensitivity filter. Repeatable.
    #[arg(long = "id", value_parser = DocumentId::parse, requires = "out")]
    ids: Vec<DocumentId>,

    /// Output path for explicitly requested IDs.
    #[arg(long, requires = "ids")]
    out: Option<PathBuf>,

    /// Output path for the title-only set in recency mode.
    #[arg(long, required_unless_present = "ids", conflicts_with = "ids")]
    out_title_only: Option<PathBuf>,

    /// Output path for the with-body set in recency mode.
    #[arg(long, required_unless_present = "ids", conflicts_with = "ids")]
    out_with_body: Option<PathBuf>,

    /// Write one JSON summary to stdout.
    #[arg(long)]
    pub(super) json: bool,
}

pub(super) enum Selection {
    VettedIds {
        ids: Vec<DocumentId>,
        out: PathBuf,
    },
    Recent {
        out_title_only: PathBuf,
        out_with_body: PathBuf,
    },
}

impl Cli {
    pub(super) fn selection(&self) -> anyhow::Result<Selection> {
        if self.json {
            anyhow::ensure!(
                [&self.out, &self.out_title_only, &self.out_with_body]
                    .into_iter()
                    .flatten()
                    .all(|path| path.to_str().is_some()),
                "--json requires UTF-8 output paths",
            );
        }

        if let Some(out) = &self.out {
            return Ok(Selection::VettedIds {
                ids: self.ids.clone(),
                out: out.clone(),
            });
        }

        let out_title_only = self
            .out_title_only
            .clone()
            .context("missing title-only output path")?;
        let out_with_body = self
            .out_with_body
            .clone()
            .context("missing with-body output path")?;
        anyhow::ensure!(
            out_title_only != out_with_body,
            "corpus output paths must be distinct"
        );

        Ok(Selection::Recent {
            out_title_only,
            out_with_body,
        })
    }
}

#[derive(Serialize)]
pub(super) struct CorpusFile {
    pub(super) path: PathBuf,
    pub(super) tasks: usize,
}

#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(super) enum Report {
    Explicit {
        requested: usize,
        corpus: CorpusFile,
    },
    Recent {
        scanned: usize,
        dropped: usize,
        title_only: CorpusFile,
        with_body: CorpusFile,
    },
}

pub(super) fn write_report(mut output: impl Write, json: bool, report: &Report) -> io::Result<()> {
    if json {
        return write_json(output, report);
    }
    match report {
        Report::Explicit { requested, corpus } => writeln!(
            output,
            "Wrote {}/{} requested task(s) to {}",
            corpus.tasks,
            requested,
            corpus.path.display(),
        ),
        Report::Recent {
            scanned,
            dropped,
            title_only,
            with_body,
        } => {
            writeln!(
                output,
                "Scanned {scanned} task(s) and dropped {dropped} sensitive or unfetchable task(s)."
            )?;
            writeln!(
                output,
                "Wrote {} title-only task(s) to {}",
                title_only.tasks,
                title_only.path.display()
            )?;
            writeln!(
                output,
                "Wrote {} with-body task(s) to {}",
                with_body.tasks,
                with_body.path.display()
            )
        }
    }
}
