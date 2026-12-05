//! `teammates_admin`: the one operator CLI for agent teammates:
//! `teammates_admin --env <local|dev|prod> <area> <verb>`. Every area but
//! `mail` and `channels` is a thin client of the control plane's one
//! endpoint. Output is a table, or JSON with `--json`; the exit code says
//! how a run ended ([`cli::Exit`]). See `AGENTS.md` for the rules every
//! subcommand keeps.

mod agents;
mod channels;
mod cli;
mod computers;
mod confirm;
mod control_plane;
mod harness;
mod hosts;
#[cfg(feature = "mail")]
mod mail;
mod proxies;
mod runtime;
mod status;
mod table;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::cli::{Context, Env};

#[derive(Parser)]
#[command(name = "teammates_admin", about = "Operator tools for agent teammates")]
struct Cli {
    /// The environment to act on. Required: nothing defaults to prod.
    #[arg(long, value_enum, global = true)]
    env: Option<Env>,
    /// Print the outcome as JSON, for scripts.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The environment at a glance: desired runtime, hosts, proxy pool.
    Status,
    /// Agent teammates: list, show, remove on the owner's behalf, restart.
    #[command(subcommand)]
    Agents(agents::AgentCommandLine),
    /// Firecracker hosts: list, show, register, edit.
    #[command(subcommand)]
    Hosts(hosts::HostCommandLine),
    /// Agent teammates' Firecracker computers.
    #[command(subcommand)]
    Computers(computers::ComputerCommandLine),
    /// Residential browser proxies leased by agent teammates.
    #[command(subcommand)]
    Proxies(proxies::ProxyCommandLine),
    /// The runtime every teammate runs, and one computer's update.
    #[command(subcommand)]
    Runtime(runtime::RuntimeCommandLine),
    /// Agent teammates' mailboxes at the mail provider.
    #[cfg(feature = "mail")]
    #[command(subcommand)]
    Mail(mail::MailCommand),
    /// Teammate runtime release channels.
    #[command(subcommand)]
    Channels(channels::ChannelCommand),
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let Some(env) = cli.env else {
        eprintln!("give --env local, dev or prod: nothing defaults to an environment");
        return cli::Exit::Usage.code();
    };
    let context = Context {
        env: env.into(),
        json: cli.json,
    };
    let outcome = match cli.command {
        Command::Status => status::run(context).await,
        Command::Agents(command) => agents::run(command, context).await,
        Command::Hosts(command) => hosts::run(command, context).await,
        Command::Computers(command) => computers::run(command, context).await,
        Command::Proxies(command) => proxies::run(command, context).await,
        Command::Runtime(command) => runtime::run(command, context).await,
        #[cfg(feature = "mail")]
        Command::Mail(command) => mail::run(command, context.env).await.map_err(Into::into),
        Command::Channels(command) => channels::run(command, context.env)
            .await
            .map_err(Into::into),
    };
    match outcome {
        Ok(()) => cli::Exit::Ok.code(),
        Err(failure) => {
            eprintln!("{}", failure.report);
            failure.exit.code()
        }
    }
}
