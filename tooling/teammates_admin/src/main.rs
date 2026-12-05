//! `teammates_admin`: the one operator CLI for agent teammates. Each area is
//! a subcommand module that composes its domain's service from its own
//! adapters and reads only the config it needs. See `AGENTS.md` for the
//! layout and the rules every subcommand keeps.

mod agents;
mod channels;
mod computers;
mod confirm;
mod control_plane;
#[cfg(feature = "mail")]
mod environment;
mod harness;
mod hosts;
#[cfg(feature = "mail")]
mod mail;
mod proxies;
mod runtime;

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
    #[cfg(feature = "mail")]
    #[command(subcommand)]
    Mail(mail::MailCommand),
    /// Residential browser proxies leased by agent teammates.
    #[command(subcommand)]
    Proxies(proxies::ProxyCommandLine),
    /// Agent teammates: list, show, remove on the owner's behalf, restart.
    #[command(subcommand)]
    Agents(agents::AgentCommandLine),
    /// Firecracker hosts: register one, and its admission and overcommit.
    #[command(subcommand)]
    Hosts(hosts::HostCommandLine),
    /// Agent teammates' Firecracker computers.
    #[command(subcommand)]
    Computers(computers::ComputerCommandLine),
    /// Teammate runtime release channels.
    #[command(subcommand)]
    Channels(channels::ChannelCommand),
    /// The runtime every teammate runs, and one computer's update.
    #[command(subcommand)]
    Runtime(runtime::RuntimeCommandLine),
}

#[tokio::main]
async fn main() -> ExitCode {
    let outcome = match Cli::parse().command {
        #[cfg(feature = "mail")]
        Command::Mail(command) => mail::run(command).await,
        Command::Proxies(command) => proxies::run(command).await,
        Command::Agents(command) => agents::run(command).await,
        Command::Hosts(command) => hosts::run(command).await,
        Command::Computers(command) => computers::run(command).await,
        Command::Channels(command) => channels::run(command).await,
        Command::Runtime(command) => runtime::run(command).await,
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            eprintln!("{report}");
            ExitCode::FAILURE
        }
    }
}
