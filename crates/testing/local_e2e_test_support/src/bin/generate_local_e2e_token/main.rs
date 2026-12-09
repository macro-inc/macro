//! Generate a local E2E Macro API JWT using the shared Rust token encoder.

mod core;
mod inbound;
mod outbound;

use std::{io, process::ExitCode};

use clap::Parser as _;

use inbound::Cli;
use outbound::LocalE2eTokenAdapter;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let adapter = LocalE2eTokenAdapter::new();
    let outcome = inbound::execute(cli, &adapter, io::stdout().lock(), io::stderr().lock());

    outcome.into()
}
