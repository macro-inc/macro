//! Operator CLI that stores `email_attachments.shown_inline` for attachments
//! already linked to a document, so the CRM Files list can leave out the ones
//! their message shows inline (signature images).
//!
//! Walks `document_email` in attachment id order, one page per short write
//! transaction, and fills only attachments that have a Content-ID and no
//! value yet, skipping rows another transaction holds. Rerunning it is safe:
//! a filled row is never rewritten. Previews by default on a read-only
//! connection; `--execute` writes after confirmation or `--yes`.

mod inbound;
mod outbound;
#[cfg(test)]
mod test;

use std::{
    io::{self, IsTerminal as _},
    process::ExitCode,
};

use clap::Parser as _;
use email_db_client::attachments::provider::{
    fill_missing_shown_inline, shown_inline_backfill_page,
};
use rootcause::{Report, report};
use sqlx::PgPool;
use tracing_subscriber::util::SubscriberInitExt as _;
use uuid::Uuid;

use inbound::{Cli, Mode, Outcome, Summary};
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
            eprintln!("Backfill failed: {}", error.format_current_context());
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(name = "shown_inline_backfill.run", skip_all, fields(mode = ?cli.mode()))]
async fn run(cli: Cli) -> Result<Outcome, Report> {
    let stdin = io::stdin();
    let stderr = io::stderr();
    if cli.needs_confirmation() && !(stdin.is_terminal() && stderr.is_terminal()) {
        eprintln!("Backfill refused: use a terminal or pass --yes with --execute");
        return Ok(Outcome::Refused);
    }

    let target = match Target::new(cli.env.into(), cli.tunnel_port).and_then(|target| {
        target
            .check_process_overrides(std::env::vars_os().map(|(key, _)| key))
            .map(|()| target)
    }) {
        Ok(target) => target,
        Err(error) => {
            eprintln!("Backfill refused: {}", error.format_current_context());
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
    if cli.needs_confirmation()
        && !inbound::confirm(
            stdin.lock(),
            stderr.lock(),
            target.environment(),
            &database_target.host,
            &database,
            tunnel.as_deref(),
        )
    {
        eprintln!("Backfill refused: confirmation was not received");
        return Ok(Outcome::Refused);
    }

    tracing::info!(
        environment = %target.environment(),
        host = database_target.host.as_str(),
        tunnel = tunnel.as_deref(),
        database,
        ?mode,
        "starting shown-inline backfill"
    );
    let pool = outbound::connect(database_target.options).await?;
    let (summary, outcome) = backfill(&pool, &cli).await;
    inbound::write_summary(io::stdout().lock(), cli.json, &summary)
        .map_err(|_| report!("could not write the summary"))?;
    Ok(outcome)
}

/// Runs pages until the last linked attachment or `--max-batches`. A failed
/// page stops the run; the summary's `next_after` is the last page committed.
async fn backfill(pool: &PgPool, cli: &Cli) -> (Summary, Outcome) {
    let mode = cli.mode();
    let mut summary = Summary {
        mode: Some(mode),
        ..Summary::default()
    };
    let mut cursor = cli.after.unwrap_or(Uuid::nil());
    loop {
        if cli
            .max_batches
            .is_some_and(|max| summary.batches >= max.get())
        {
            summary.next_after = Some(cursor);
            return (summary, Outcome::Success);
        }
        match run_page(pool, mode, cursor, cli.batch_size).await {
            Ok(None) => {
                summary.complete = true;
                return (summary, Outcome::Success);
            }
            Ok(Some(page)) => {
                summary.batches += 1;
                summary.scanned += page.scanned;
                summary.pending += page.pending;
                summary.filled += page.filled;
                summary.skipped += page.skipped;
                cursor = page.last;
                tracing::info!(
                    batch = summary.batches,
                    after = %cursor,
                    scanned = summary.scanned,
                    pending = summary.pending,
                    filled = summary.filled,
                    "processed page"
                );
            }
            Err(error) => {
                tracing::error!(
                    error = %error.format_current_context(),
                    after = %cursor,
                    "page failed"
                );
                summary.next_after = Some(cursor);
                return (summary, Outcome::Failed);
            }
        }
    }
}

struct Page {
    last: Uuid,
    scanned: u64,
    pending: u64,
    filled: u64,
    skipped: u64,
}

#[tracing::instrument(
    name = "shown_inline_backfill.page",
    skip(pool),
    fields(scanned = tracing::field::Empty, filled = tracing::field::Empty)
)]
async fn run_page(
    pool: &PgPool,
    mode: Mode,
    after: Uuid,
    batch_size: u16,
) -> Result<Option<Page>, Report> {
    let rows = shown_inline_backfill_page(pool, after, i64::from(batch_size))
        .await
        .inspect_err(|error| tracing::error!(error = ?error, "page query failed"))
        .map_err(|_| report!("could not read a page of linked attachments"))?;
    let Some(last) = rows.last().map(|row| row.id) else {
        return Ok(None);
    };
    let pending: Vec<Uuid> = rows
        .iter()
        .filter(|row| row.pending)
        .map(|row| row.id)
        .collect();
    let filled = match mode {
        Mode::Execute if !pending.is_empty() => {
            let mut transaction = pool
                .begin()
                .await
                .map_err(|_| report!("could not start a write transaction"))?;
            let filled = fill_missing_shown_inline(&mut transaction, &pending)
                .await
                .inspect_err(|error| tracing::error!(error = ?error, "page write failed"))
                .map_err(|_| report!("could not store the page's shown-inline values"))?;
            transaction
                .commit()
                .await
                .map_err(|_| report!("could not commit the page"))?;
            filled
        }
        Mode::Execute | Mode::DryRun => 0,
    };
    let span = tracing::Span::current();
    span.record("scanned", rows.len());
    span.record("filled", filled);

    let pending = pending.len() as u64;
    Ok(Some(Page {
        last,
        scanned: rows.len() as u64,
        pending,
        filled,
        skipped: match mode {
            Mode::Execute => pending.saturating_sub(filled),
            Mode::DryRun => 0,
        },
    }))
}
