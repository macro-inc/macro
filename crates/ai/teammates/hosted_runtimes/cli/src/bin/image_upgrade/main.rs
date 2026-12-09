use std::{
    io::{self, IsTerminal},
    process::ExitCode,
};

use clap::{Parser, error::ErrorKind};
use tracing_subscriber::EnvFilter;

mod database;
mod inbound;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = match inbound::Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            let outcome = match error.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => inbound::Outcome::Success,
                _ => inbound::Outcome::ArgumentError,
            };
            if error.print().is_err() {
                return inbound::Outcome::Failure.into();
            }
            return outcome.into();
        }
    };

    database::init_tracing(EnvFilter::from_default_env());
    let stdin = io::stdin();
    let mut stderr = io::stderr();
    let interactive = stdin.is_terminal() && stderr.is_terminal();

    inbound::run(
        cli,
        std::env::vars_os().map(|(key, _)| key),
        interactive,
        &mut stdin.lock(),
        &mut io::stdout(),
        &mut stderr,
    )
    .await
    .into()
}
