//! Macro Connect's HTTP API: parses its arguments and config, and runs the
//! service or one of its subcommands (`connect_server`).

use clap::{Parser, Subcommand};
use connect_platform::Telemetry;
use connect_registry::all_apps;
use connect_server::{cli, config, run::run};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    CreateCustomer {
        name: String,
        #[arg(long = "redirect-origin", required = true)]
        redirect_origin: Vec<String>,
    },
    SetRedirectOrigins {
        customer_id: uuid::Uuid,
        #[arg(required = true)]
        origins: Vec<String>,
    },
    /// Prints a new operator key, then the hash to add to
    /// `CONNECT_OPERATOR_KEY_HASHES`. Touches no config and no database.
    MintOperatorKey,
    /// Prints a new base32 TOTP secret for `CONNECT_ADMIN_TOTP_SECRET`.
    MintTotpSecret,
    /// Reads a base32 TOTP secret from stdin and prints its current code: the
    /// operator API's `x-connect-operator-otp`, or `/admin`'s authenticator code.
    TotpCode,
}

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::MintOperatorKey) => {
            cli::mint_operator_key();
            return Ok(());
        }
        Some(Command::MintTotpSecret) => {
            cli::mint_totp_secret();
            return Ok(());
        }
        Some(Command::TotpCode) => return cli::totp_code(),
        _ => {}
    }
    let apps = all_apps().map_err(rootcause::Report::new)?;
    let (config, source) = config::load(apps)?;
    let telemetry = Telemetry::init("connect_api", &source)?;
    if let Some(path) = source.optional("CONNECT_VENDOR_MOCKS") {
        tracing::info!(
            "vendor mocks: {} apps served from {}",
            config.apps.len(),
            path
        );
    }
    drop(source);
    let result = match cli.command {
        Some(Command::CreateCustomer {
            name,
            redirect_origin,
        }) => cli::create_customer(&config, &name, &redirect_origin).await,
        Some(Command::SetRedirectOrigins {
            customer_id,
            origins,
        }) => cli::set_redirect_origins(&config, customer_id, &origins).await,
        Some(Command::MintOperatorKey | Command::MintTotpSecret | Command::TotpCode) | None => {
            run(&config).await
        }
    };
    telemetry.shutdown()?;
    result
}
