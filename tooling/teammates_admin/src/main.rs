//! `teammates_admin`: the one operator CLI for agent teammates:
//! `teammates_admin --env <local|dev|prod> <area> <verb>`. Most areas call
//! the harness control plane. Output
//! is a table, or JSON with `--json`; the exit code says how a run ended
//! ([`cli::Exit`]). See `AGENTS.md` for the rules every subcommand keeps.

//! Without the `operator` feature it is only `guest serve`.

#[cfg(feature = "operator")]
mod agents;
#[cfg(feature = "operator")]
mod brain_migrations;
#[cfg(feature = "operator")]
mod channels;
#[cfg(feature = "operator")]
mod cli;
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
#[cfg(feature = "operator")]
mod status;
#[cfg(feature = "operator")]
mod table;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[cfg(feature = "operator")]
use crate::cli::{Context, Env};

#[derive(Parser)]
#[command(name = "teammates_admin", about = "Operator tools for agent teammates")]
struct Cli {
    /// The environment to act on. Required: nothing defaults to prod.
    #[cfg(feature = "operator")]
    #[arg(long, value_enum, global = true)]
    env: Option<Env>,
    /// Print the outcome as JSON, for scripts.
    #[cfg(feature = "operator")]
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[cfg(feature = "operator")]
    #[command(flatten)]
    Operator(OperatorCommand),
    /// The teammate guest daemon, on an agent teammate's computer. Takes no
    /// `--env`: it serves the computer it runs on.
    #[command(subcommand)]
    Guest(guest::GuestCommand),
}

#[cfg(feature = "operator")]
#[derive(Subcommand)]
enum OperatorCommand {
    /// The environment at a glance: desired runtime, hosts, proxy pool.
    Status,
    /// Agent teammates: list, show, remove on the owner's behalf, restart.
    #[command(subcommand)]
    Agents(agents::AgentCommandLine),
    /// Read teammates' brain migration answers.
    #[command(subcommand)]
    BrainMigrations(brain_migrations::BrainMigrationCommand),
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
    /// Published images, and the image each family of computers runs.
    #[command(subcommand)]
    Images(images::ImagesCommandLine),
    /// Agent teammates' mailboxes at the mail provider.
    #[command(subcommand)]
    Mail(mail::MailCommandLine),
    /// Teammate runtime release channels.
    #[command(subcommand)]
    Channels(channels::ChannelCommand),
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Guest(command) => match guest::run(command).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(report) => {
                eprintln!("{report}");
                ExitCode::FAILURE
            }
        },
        #[cfg(feature = "operator")]
        Command::Operator(command) => operate(cli.env, cli.json, command).await,
    }
}

#[cfg(feature = "operator")]
async fn operate(env: Option<Env>, json: bool, command: OperatorCommand) -> ExitCode {
    #[cfg(feature = "release")]
    let command = match command {
        OperatorCommand::Runtime(runtime::RuntimeCommandLine::Publish(args)) => {
            return finish(runtime::release(args).await);
        }
        command => command,
    };
    let Some(env) = env else {
        eprintln!("give --env local, dev or prod: nothing defaults to an environment");
        return cli::Exit::Usage.code();
    };
    let context = Context {
        env: env.into(),
        json,
    };
    let outcome = match command {
        OperatorCommand::Status => status::run(context).await,
        OperatorCommand::Agents(command) => agents::run(command, context).await,
        OperatorCommand::BrainMigrations(command) => brain_migrations::run(command, context).await,
        OperatorCommand::Hosts(command) => hosts::run(command, context).await,
        OperatorCommand::Computers(command) => computers::run(command, context).await,
        OperatorCommand::Proxies(command) => proxies::run(command, context).await,
        OperatorCommand::Runtime(command) => runtime::run(command, context).await,
        OperatorCommand::Images(command) => images::run(command, context).await,
        OperatorCommand::Mail(command) => mail::run(command, context).await,
        OperatorCommand::Channels(command) => channels::run(command, context.env)
            .await
            .map_err(Into::into),
    };
    finish(outcome)
}

#[cfg(feature = "operator")]
fn finish(outcome: cli::Outcome) -> ExitCode {
    match outcome {
        Ok(()) => cli::Exit::Ok.code(),
        Err(failure) => {
            eprintln!("{}", failure.report);
            failure.exit.code()
        }
    }
}
