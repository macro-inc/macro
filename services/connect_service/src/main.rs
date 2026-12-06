//! Macro Connect's HTTP API: parses its arguments and config, and runs the
//! service or one of its subcommands (`connect_server`).

use clap::{Parser, Subcommand};
use connect_registry::all_apps;
use connect_server::{cli, config, run::run};
use macro_entrypoint::MacroEntrypoint;
use tokio_util::sync::CancellationToken;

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
    // Print-only commands start no telemetry and read no config, so scripts
    // read clean stdout (`local.sh` reads mint-operator-key's two lines).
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
    // No OTLP collector runs beside Connect: spans stay local through
    // `OTEL_TRACES_SAMPLER=always_off`, and metrics aren't exported at all.
    let telemetry = MacroEntrypoint::default().without_metrics().init();
    let result = serve_or_command(cli.command).await;
    telemetry.shutdown();
    result
}

async fn serve_or_command(command: Option<Command>) -> Result<(), rootcause::Report> {
    let apps = all_apps().map_err(rootcause::Report::new)?;
    let config = config::load(apps)?;
    match command {
        Some(Command::CreateCustomer {
            name,
            redirect_origin,
        }) => cli::create_customer(&config, &name, &redirect_origin).await,
        Some(Command::SetRedirectOrigins {
            customer_id,
            origins,
        }) => cli::set_redirect_origins(&config, customer_id, &origins).await,
        Some(Command::MintOperatorKey | Command::MintTotpSecret | Command::TotpCode) | None => {
            let shutdown = CancellationToken::new();
            tokio::spawn({
                let shutdown = shutdown.clone();
                async move {
                    macro_entrypoint::shutdown_signal().await;
                    shutdown.cancel();
                }
            });
            run(&config, shutdown).await
        }
    }
}
