//! Fold a recorded agent session into messages and print them.
//!
//! A throwaway [`LogRepo`](agent_fold_core::ports::LogRepo) over the JSONL file
//! answers the port, the log is read through it and folded with
//! [`FoldMachineImpl`](agent_fold_core::fold::FoldMachineImpl), and this binary
//! owns what the folded vocabulary looks like as terminal text or JSON - the
//! rendering the library deliberately leaves to its callers.
//!
//! ```sh
//! cargo run -p agent_fold_cli --bin fold_jsonl -- ~/.agent_runtime_sessions/<id>.jsonl
//! cargo run -p agent_fold_cli --bin fold_jsonl -- --json ~/.agent_runtime_sessions/<id>.jsonl
//! ```

mod core;
mod inbound;
mod outbound;

#[cfg(test)]
mod test;

use std::io;
use std::process::ExitCode;

use clap::Parser;

use crate::core::RecordingReader;
use crate::inbound::{Cli, Outcome};
use crate::outbound::FsRecordingReader;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let reader = FsRecordingReader;
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    run(&cli, &reader, &mut stdout, &mut stderr).await.into()
}

/// Load, fold, and render one recording, directing command output to `stdout`
/// and errors strictly to `stderr`.
async fn run(
    cli: &Cli,
    reader: &impl RecordingReader,
    stdout: &mut impl io::Write,
    stderr: &mut impl io::Write,
) -> Outcome {
    let folded = match core::load_and_fold(reader, &cli.recording).await {
        Ok(folded) => folded,
        Err(error) => {
            inbound::write_load_error(stderr, &cli.recording, &error);
            return Outcome::Failed;
        }
    };

    if let Err(error) = inbound::write_output(stdout, cli.json, &folded) {
        inbound::write_output_error(stderr, &error);
        return Outcome::Failed;
    }

    Outcome::Success
}
