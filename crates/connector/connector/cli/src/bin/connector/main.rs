//! `connector`: the operator's command line for the connector service.
//!
//! One module per subcommand group; `main` only registers them, so the tree
//! here stays small:
//!
//! - `token`: `keygen` (a local connector-token key pair) and `mint-token`
//!   (a connector token for curl; `ENVIRONMENT=local` only).
//! - `client`: a mock Macro on the private API (providers, connect, calls,
//!   MCP, disconnect, and `check`, the live check).

mod client;
mod token;

use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "connector", about = "Operate the connector service")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Generate a connector-token key pair (local runs).
    Keygen(token::KeygenArgs),
    /// Print a connector token (a bearer for the private API). Local only.
    MintToken(token::MintTokenArgs),
    /// Use the private API as Macro would: connect, call, check.
    Client(Box<client::ClientArgs>),
}

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    match Cli::parse().command {
        Command::Keygen(args) => token::keygen(args),
        Command::MintToken(args) => token::mint_token(args).await,
        Command::Client(args) => client::run(*args).await,
    }
}
