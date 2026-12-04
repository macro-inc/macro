//! `teammates_admin`: the one operator CLI for agent teammates. Each area is
//! a subcommand module that composes its domain's service from its own
//! adapters and reads only the config it needs. See `AGENTS.md` for the
//! layout and the rules every subcommand keeps.

mod computers;
mod confirm;
mod environment;
mod harness;
mod mail;
mod proxies;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "teammates_admin", about = "Operator tools for agent teammates")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Agent teammates' mailboxes at the mail provider.
    #[command(subcommand)]
    Mail(mail::MailCommand),
    /// Residential browser proxies leased by agent teammates.
    #[command(subcommand)]
    Proxies(proxies::ProxyCommand),
    /// Agent teammates' Firecracker computers.
    #[command(subcommand)]
    Computers(computers::ComputerCommand),
}

#[tokio::main]
async fn main() -> ExitCode {
    let outcome = match Cli::parse().command {
        Command::Mail(command) => mail::run(command).await,
        Command::Proxies(command) => proxies::run(command).await,
        Command::Computers(command) => computers::run(command).await,
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            eprintln!("{report}");
            ExitCode::FAILURE
        }
    }
}
