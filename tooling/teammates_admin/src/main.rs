//! `teammates_admin`: the one operator CLI for agent teammates. Each area is
//! a subcommand module that composes its domain's service from its own
//! adapters and reads only the config it needs. See `AGENTS.md` for the
//! layout and the rules every subcommand keeps.

//! Without the `operator` feature it is only `guest serve`.

#[cfg(feature = "operator")]
mod agents;
#[cfg(feature = "operator")]
mod channels;
#[cfg(feature = "operator")]
mod computers;
#[cfg(feature = "operator")]
mod confirm;
#[cfg(feature = "operator")]
mod control_plane;
mod guest;
#[cfg(feature = "operator")]
mod harness;
#[cfg(feature = "operator")]
mod hosts;
#[cfg(feature = "operator")]
mod images;
#[cfg(feature = "operator")]
mod mail;
#[cfg(feature = "operator")]
mod proxies;
#[cfg(feature = "operator")]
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
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Mail(mail::MailCommandLine),
    /// Residential browser proxies leased by agent teammates.
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Proxies(proxies::ProxyCommandLine),
    /// Agent teammates: list, show, remove on the owner's behalf, restart.
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Agents(agents::AgentCommandLine),
    /// Firecracker hosts: register one, and its admission and overcommit.
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Hosts(hosts::HostCommandLine),
    /// Agent teammates' Firecracker computers.
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Computers(computers::ComputerCommandLine),
    /// Teammate runtime release channels.
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Channels(channels::ChannelCommand),
    /// The runtime every teammate runs, and one computer's update.
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Runtime(runtime::RuntimeCommandLine),
    /// Published images, and the image each family of computers runs.
    #[cfg(feature = "operator")]
    #[command(subcommand)]
    Images(images::ImagesCommandLine),
    /// The teammate guest daemon, on an agent teammate's computer.
    #[command(subcommand)]
    Guest(guest::GuestCommand),
}

#[tokio::main]
async fn main() -> ExitCode {
    let outcome = match Cli::parse().command {
        #[cfg(feature = "operator")]
        Command::Mail(command) => mail::run(command).await,
        #[cfg(feature = "operator")]
        Command::Proxies(command) => proxies::run(command).await,
        #[cfg(feature = "operator")]
        Command::Agents(command) => agents::run(command).await,
        #[cfg(feature = "operator")]
        Command::Hosts(command) => hosts::run(command).await,
        #[cfg(feature = "operator")]
        Command::Computers(command) => computers::run(command).await,
        #[cfg(feature = "operator")]
        Command::Channels(command) => channels::run(command).await,
        #[cfg(feature = "operator")]
        Command::Runtime(command) => runtime::run(command).await,
        #[cfg(feature = "operator")]
        Command::Images(command) => images::run(command).await,
        Command::Guest(command) => guest::run(command).await,
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(report) => {
            eprintln!("{report}");
            ExitCode::FAILURE
        }
    }
}
