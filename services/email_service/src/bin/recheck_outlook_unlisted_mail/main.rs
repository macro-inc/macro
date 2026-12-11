//! Operator CLI that has the sync workers read again the Outlook mail stored
//! in folders the mailbox's folder catalog does not list. Mail deleted for
//! good before discovery recorded the Recoverable Items folders was stored
//! that way and shows in Archived and All mail until something reads it.
//! Each message is queued as import work, one batch per mailbox at a time,
//! and the workers settle it as reconciliation settles any message: mail
//! deleted for good or gone leaves Macro, anything else stays.
//!
//! Counts by default on a read-only connection; `--execute` queues after
//! confirmation or `--yes`. Rerunning it is safe: settled mail is no longer a
//! candidate, and a mailbox with import work queued is skipped.
//!
//! Procedure: `docs/runbooks/outlook-unlisted-mail-recheck.md`.

mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::{
    io::{self, IsTerminal as _},
    process::ExitCode,
};

use clap::Parser as _;
use email_core::mailbox::unlisted_recheck::UnlistedRecheckService;
use email_core::models::UserProvider;
use email_outbound::mailbox_pg::PgMailboxSync;
use rootcause::{Report, report};
use sqlx::PgPool;
use tracing_subscriber::util::SubscriberInitExt as _;

use inbound::{Cli, Destination, Outcome};
use outbound::Target;

#[tokio::main]
async fn main() -> ExitCode {
    // Both rustls crypto backends are in this binary's dependency graph, so
    // rustls can't choose one for a TLS connection on its own.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let cli = Cli::parse();
    outbound::subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::INFO.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("Recheck failed: {}", error.format_current_context());
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(
    name = "outlook.unlisted_recheck.run",
    skip_all,
    fields(mode = ?cli.mode(), concurrency = cli.concurrency, batch_size = cli.batch_size)
)]
async fn run(cli: Cli) -> Result<Outcome, Report> {
    let stdin = io::stdin();
    let stderr = io::stderr();
    if cli.needs_confirmation() && !(stdin.is_terminal() && stderr.is_terminal()) {
        eprintln!("Recheck refused: use a terminal or pass --yes with --execute");
        return Ok(Outcome::Refused);
    }

    let target = match Target::new(cli.env.into(), cli.tunnel_port).and_then(|target| {
        target
            .check_process_overrides(std::env::vars_os().map(|(key, _)| key))
            .map(|()| target)
    }) {
        Ok(target) => target,
        Err(error) => {
            eprintln!("Recheck refused: {}", error.format_current_context());
            return Ok(Outcome::Refused);
        }
    };

    let mode = cli.mode();
    let database_target = target.database_options(mode).await?;
    let tunnel = database_target.tunnel();
    let database = database_target
        .options
        .get_database()
        .ok_or_else(|| report!("database name not resolved"))?
        .to_owned();
    let destination = Destination {
        environment: target.environment(),
        host: &database_target.host,
        database: &database,
        tunnel: tunnel.as_deref(),
    };
    if cli.needs_confirmation()
        && !inbound::confirm(stdin.lock(), stderr.lock(), &destination, &cli)
    {
        eprintln!("Recheck refused: confirmation was not received");
        return Ok(Outcome::Refused);
    }

    tracing::info!(
        environment = %target.environment(),
        host = database_target.host.as_str(),
        tunnel = tunnel.as_deref(),
        database,
        ?mode,
        "starting outlook unlisted recheck"
    );
    let pool = outbound::connect(database_target.options, cli.concurrency).await?;
    let report = recheck(pool, &cli).await?;
    inbound::write_report(io::stdout().lock(), cli.json, &report)
        .map_err(|_| report!("could not write the report"))?;
    Ok(report.outcome())
}

/// Visits the selected links and collects their outcomes. A link that fails
/// is reported and the run goes on with the rest.
async fn recheck(pool: PgPool, cli: &Cli) -> Result<inbound::Report, Report> {
    let mode = cli.mode();
    let service = UnlistedRecheckService::new(
        PgMailboxSync::new(pool, UserProvider::Outlook),
        usize::from(cli.batch_size),
    );
    let links = service
        .links(cli.requested_links())
        .await
        .map_err(|_| report!("could not list the Outlook links"))?;
    tracing::info!(
        links = links.len(),
        "outlook unlisted recheck links selected"
    );
    let mut report = inbound::Report::new(mode);
    for (link_id, result) in service.run(links, usize::from(cli.concurrency), mode).await {
        match result {
            Ok(link) => report.add(link.outcome, &link.counts),
            Err(_) => report.fail(link_id),
        }
    }
    let totals = report.counts;
    tracing::info!(
        failed = report.failed.len(),
        recoverable = totals.recoverable,
        other = totals.other,
        queued = totals.queued,
        settled = totals.settled,
        found = totals.found,
        abandoned = totals.abandoned,
        "outlook unlisted recheck finished"
    );
    Ok(report)
}
