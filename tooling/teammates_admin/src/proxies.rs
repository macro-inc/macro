//! `teammates_admin proxies`: import residential browser proxies, read the
//! pool's counts, and serve the waiting line, through agent_harness_service's
//! internal `/internal/browser-proxies` routes. The service encrypts the
//! sign-ins with its own KMS grant, so the operator needs no AWS or database
//! access: only the environment's internal API key.
//!
//! It prints counts only: never a proxy's host or sign-in, and never the
//! list it reads.

use std::path::PathBuf;
use std::time::Duration;

use chrono::NaiveDate;
use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
use macro_env_var::env_vars;
use reqwest::header::{HeaderMap, HeaderValue};
use serde::Serialize;
use service_urls::AgentHarnessServiceUrl;
use zeroize::Zeroizing;
use {
    team_agents_core::browser_network::ProxyCountry, team_agents_core::browser_network::ProxyScheme,
};
use {
    team_agents_inbound::browser_proxies_router::DrainView,
    team_agents_inbound::browser_proxies_router::ImportView,
    team_agents_inbound::browser_proxies_router::StatusView,
};

use crate::harness::Harness;

/// How long one call may take: an import checks nothing, but writes the
/// whole list and serves the line in one transaction.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, clap::Subcommand)]
pub enum ProxyCommand {
    /// Add or update proxies from a provider's list: one
    /// `host:port:username:password` per line. A proxy already in the pool
    /// (by host, lowercased, and port) gets the list's sign-in, country and
    /// expiry, and is healthy again; a bad one listed unchanged is revived.
    /// A list naming one host:port twice with different sign-ins is
    /// refused. Waiting agents are served afterwards.
    Import {
        /// The list. Read, never printed.
        file: PathBuf,
        /// Where the list's exit IPs are (ISO 3166-1 alpha-2, e.g. `US`).
        #[arg(long)]
        country: ProxyCountry,
        /// How to talk to the proxies.
        #[arg(long, default_value = "http")]
        scheme: ProxyScheme,
        /// The last day (UTC) the provider serves them; they lapse after.
        #[arg(long)]
        expires: Option<NaiveDate>,
    },
    /// The pool's counts.
    Status,
    /// Serve the whole waiting line now, rather than at the service's next
    /// round: until no proxy is free or no waiter whose computer is asking
    /// is left.
    Drain,
}

/// The import body: the list's lines, wiped when dropped.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportBody<'list> {
    country: ProxyCountry,
    scheme: ProxyScheme,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires: Option<NaiveDate>,
    lines: Vec<&'list str>,
}

const ROUTES: &str = "/internal/browser-proxies";

/// Run one `proxies` subcommand.
pub async fn run(command: ProxyCommand) -> Result<(), rootcause::Report> {
    let harness = Harness::new(REQUEST_TIMEOUT)?;
    match command {
        ProxyCommand::Import {
            file,
            country,
            scheme,
            expires,
        } => {
            let list = Zeroizing::new(std::fs::read_to_string(&file)?);
            let report: ImportView = harness
                .post(
                    &format!("{ROUTES}/import"),
                    Some(&ImportBody {
                        country,
                        scheme,
                        expires,
                        lines: list.lines().collect(),
                    }),
                )
                .await?;
            println!(
                "read {}: added {}, rotated {}, revived {}, unchanged {}; {} waiting agents served",
                report.read,
                report.added,
                report.rotated,
                report.revived,
                report.unchanged,
                report.assigned
            );
        }
        ProxyCommand::Status => {
            print_status(&harness.get(&format!("{ROUTES}/status")).await?);
        }
        ProxyCommand::Drain => {
            let drained: DrainView = harness
                .post(&format!("{ROUTES}/drain"), None::<&()>)
                .await?;
            println!("{} waiting agents served", drained.assigned);
            print_status(&drained.status);
        }
    }
    Ok(())
}

fn print_status(counts: &StatusView) {
    println!(
        "usable {} (leased {}, free {}), bad {}, lapsed {}, waiting {} ({} asking)",
        counts.usable,
        counts.leased,
        counts.free,
        counts.bad,
        counts.lapsed,
        counts.waiting,
        counts.waiting_asking
    );
}
