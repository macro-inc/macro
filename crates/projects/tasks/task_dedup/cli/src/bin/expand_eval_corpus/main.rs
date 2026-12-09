//! Grows the semantic-eval labeled set, two ways, both label-verified.
//!
//! The eval is only as trustworthy as its ground-truth labels, so every pair
//! this tool emits is checked by an independent model before it is kept: a
//! strong oracle (Opus) proposes pairs, a different verifier (Sonnet)
//! re-judges duplicate-vs-not, and a pair is kept only when the verifier agrees
//! with its by-construction / proposed label. The judge under test in the eval
//! is Haiku, so it is deliberately excluded from this loop.
//!
//! Subcommands:
//! - `generate` — synthesizes fresh synthetic task pairs for each scenario and
//!   writes tasks + verified pairs to a local fixture.
//! - `mine` — scans already-anonymized local task snapshots for pairs fitting
//!   each scenario and writes a pairs-only local fixture.
//!
//! Both subcommands operate strictly on local files and the agent model router
//! (no database or deployment access). Progress, tracing, and errors go to
//! stderr; the final summary (or one JSON document with `--json`) goes to
//! stdout.

mod core;
mod inbound;
mod outbound;

use std::io;
use std::process::ExitCode;

use clap::Parser as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::inbound::{Cli, execute};
use crate::outbound::{FsFileStore, ModelRouterClient, subscriber};

const COMMAND: &str = "expand_eval_corpus";

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    subscriber(
        COMMAND,
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    let models = ModelRouterClient;
    let store = FsFileStore;
    execute(cli, &models, &models, &store, io::stdout(), io::stderr())
        .await
        .into()
}
