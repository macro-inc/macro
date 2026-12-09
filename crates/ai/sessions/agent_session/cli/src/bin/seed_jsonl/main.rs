//! Seed an agent session into local Postgres from a recorded JSONL session.
//!
//! The sibling `fold_jsonl` binary in `agent_fold` folds a recording in memory
//! and prints it; this local-only CLI persists the same recording into a
//! loopback Postgres instance so the session can be read back through the
//! ordinary service without running a container.
//!
//! Frames go in through `LiveSessionLogWriter` rather than the raw log repo so
//! a recording of `n` frames folds linearly rather than refolding the log on
//! every append.
//!
//! Recordings are written by `agent_session_recorder` to
//! `~/.agent_runtime_sessions/<session-id>.jsonl`: one JSON object per line,
//! carrying `agent_session_core::model::Message` fields plus a recorder
//! timestamp that is ignored here.
//!
//! ```text
//! {"ts": "...", "direction": "to_server" | "to_runtime" | "notification", "content": <envelope>}
//! ```
//!
//! ```sh
//! cargo run -p agent_session_cli --bin seed_jsonl -- \
//!     ~/.agent_runtime_sessions/<id>.jsonl \
//!     --database-url postgres://user:password@localhost:5432/macrodb
//! ```

mod core;
mod inbound;
mod outbound;

use std::{io, process::ExitCode};

use agent_session_core::model::AgentSessionId;
use clap::Parser;
use rootcause::Report;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::inbound::{Cli, Outcome};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    outbound::subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("error: {error}");
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(name = "seed_jsonl.run", skip_all)]
async fn run(cli: Cli) -> Result<Outcome, Report> {
    let target =
        match outbound::resolve_local_database(cli.database_url.as_deref(), std::env::vars_os()) {
            Ok(target) => target,
            Err(refusal) => {
                eprintln!("seed_jsonl refused: {refusal}");
                return Ok(Outcome::Refused);
            }
        };

    // Read and parse the whole recording before connecting so malformed files
    // fail before touching Postgres.
    let jsonl = outbound::read_recording_file(&cli.recording)?;
    let session_id = AgentSessionId::new();
    let entries = core::parse_recording(&jsonl, session_id).map_err(inbound::format_seed_error)?;
    let request = cli.seed_request();

    tracing::info!(
        host = target.host(),
        port = target.port(),
        database = target.database(),
        entries = entries.len(),
        "seeding local agent session"
    );

    let mut seeder = outbound::connect(target).await?;
    inbound::seed_parsed_entries(
        session_id,
        &request,
        entries,
        &mut seeder,
        cli.json,
        io::stdout().lock(),
        io::stderr().lock(),
    )
    .await?;
    Ok(Outcome::Success)
}
