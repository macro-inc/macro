//! `connect_integration`: opt-in checks against a running Connect. See the
//! library's docs for the modes.

use std::process::ExitCode;

use clap::Parser;
use connect_integration::{Args, run};

#[tokio::main]
async fn main() -> ExitCode {
    run(Args::parse()).await
}
