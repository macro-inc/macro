//! `teammates_admin proxies`: import residential browser proxies, read the
//! pool's counts, and serve the waiting line, as the control plane's
//! `proxies` commands (`POST /internal/admin`). The harness encrypts the
//! sign-ins with its own KMS grant, so the operator needs no AWS or
//! database access: only the operator key.
//!
//! It prints counts only: never a proxy's host or sign-in, and never the
//! list it reads.

use std::path::PathBuf;
use std::time::Duration;

use chrono::NaiveDate;
use team_agents_core::browser_network::{ProxyCountry, ProxyScheme};
use team_agents_core::proxy_admin::{ProxyCommand, ProxyCounts, ProxyLines, ProxyOutcome};
use teammates_control_core::{AdminCommand, AdminOutcome};
use zeroize::Zeroizing;

use crate::cli::{Context, Failure, Outcome};
use crate::confirm;
use crate::control_plane::ControlPlane;

/// How long one call may take: an import checks nothing, but writes the
/// whole list and serves the line in one transaction.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, clap::Subcommand)]
pub enum ProxyCommandLine {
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
        /// Check and count the list; import nothing.
        #[arg(long)]
        dry_run: bool,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// The pool's counts.
    Status,
    /// Serve the whole waiting line now, rather than at the service's next
    /// round: until no proxy is free or no waiter whose computer is asking
    /// is left.
    Drain {
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// Run one `proxies` subcommand.
pub async fn run(command: ProxyCommandLine, context: Context) -> Outcome {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT, context.env)?;
    let command = match command {
        ProxyCommandLine::Import {
            file,
            country,
            scheme,
            expires,
            dry_run,
            yes,
        } => {
            if !dry_run {
                confirm::confirmed(
                    context.env,
                    yes,
                    &format!("Import proxies from {}", file.display()),
                    "proxy pool",
                )?;
            }
            let list = Zeroizing::new(std::fs::read_to_string(&file).map_err(Failure::failed)?);
            ProxyCommand::Import {
                country,
                scheme,
                expires,
                lines: ProxyLines::new(list.lines().map(str::to_owned).collect()),
                dry_run,
            }
        }
        ProxyCommandLine::Status => ProxyCommand::Status {},
        ProxyCommandLine::Drain { yes } => {
            confirm::confirmed(
                context.env,
                yes,
                "Assign proxies to waiting teammates",
                "proxy pool",
            )?;
            ProxyCommand::Drain {}
        }
    };
    match control_plane.run(&AdminCommand::Proxies(command)).await? {
        AdminOutcome::Proxies(outcome) => context.print(&outcome, line),
        other => Err(Failure::failed(format!(
            "the harness answered another area's outcome: {other:?}"
        ))),
    }
}

/// What an outcome prints.
fn line(outcome: &ProxyOutcome) -> String {
    match outcome {
        ProxyOutcome::Imported {
            read,
            added,
            rotated,
            revived,
            unchanged,
            assigned,
        } => format!(
            "read {read}: added {added}, rotated {rotated}, revived {revived}, unchanged {unchanged}; {assigned} waiting agents served"
        ),
        ProxyOutcome::WouldImport { read } => {
            format!("dry run: the list holds {read} proxies; nothing imported")
        }
        ProxyOutcome::Counts { counts } => counts_line(counts),
        ProxyOutcome::Drained { assigned, counts } => {
            format!("{assigned} waiting agents served; {}", counts_line(counts))
        }
    }
}

/// The pool's counts, in a line.
pub fn counts_line(counts: &ProxyCounts) -> String {
    format!(
        "usable {} (leased {}, free {}), bad {}, lapsed {}, waiting {} ({} asking)",
        counts.usable,
        counts.leased,
        counts.free,
        counts.bad,
        counts.lapsed,
        counts.waiting,
        counts.waiting_asking
    )
}
