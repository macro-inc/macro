//! Operator CLI that re-resolves automatic CRM company names, the
//! `crm_domain_directory` names of companies with no custom name, through the
//! website resolver the email workers use, so names resolved under older
//! rules (page titles such as "Welcome to …" or "Name – tagline") take the
//! site's name. A stored name today's rules refuse ("Index of /") is cleared
//! when the site gives no other, so the company shows its domain.
//!
//! A dry run, the default, reads the read replica on a read-only session,
//! fetches each site at a bounded rate, and writes the changes it would make
//! to a new plan file (mode 0600, outside any checkout); its report shows
//! counts and masked shapes only. `--execute` stores exactly the rows of the
//! given plan files on the primary, each only while the directory row still
//! holds the planned domain and old name. Custom names live on
//! `crm_companies` and are never written. Database only: it publishes no
//! events. See docs/runbooks/crm-company-name-reresolve.md.

mod core;
mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal as _},
    num::{NonZeroU16, NonZeroUsize},
    process::ExitCode,
    sync::Arc,
};

use clap::Parser as _;
use crm_outbound::unfurl_resolver::UnfurlCompanyMetadataResolver;
use rootcause::{Report, report};
use tracing_subscriber::util::SubscriberInitExt as _;
use unfurl_core::service::UnfurlServiceImpl;
use unfurl_outbound::ReqwestUnfurlFetcher;

use crate::{
    core::{DryRunOptions, Ended},
    inbound::{Cli, Mode, Outcome},
    outbound::{PgNamePages, PgNameWriter, PlanFile, ResolverRules},
};

#[tokio::main]
async fn main() -> ExitCode {
    // Both rustls crypto backends are in this binary's dependency graph, so
    // rustls can't choose one for a TLS connection on its own.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let cli = Cli::parse();
    outbound::subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("Re-resolve failed: {}", error.format_current_context());
            Outcome::Failed.into()
        }
    }
}

#[tracing::instrument(name = "crm_reresolve_company_names.run", skip_all, fields(env = ?cli.env, mode = ?cli.mode()))]
async fn run(cli: Cli) -> Result<Outcome, Report> {
    if let Some(refusal) = cli.refusal() {
        eprintln!("Re-resolve refused: {refusal}");
        return Ok(Outcome::Refused);
    }
    let stdin = io::stdin();
    let stderr = io::stderr();
    if cli.needs_confirmation() && !(stdin.is_terminal() && stderr.is_terminal()) {
        eprintln!("Re-resolve refused: use a terminal or pass --yes with --execute");
        return Ok(Outcome::Refused);
    }
    if let Err(error) =
        macro_db_operator::check_process_overrides(std::env::vars_os().map(|(key, _)| key), &[])
    {
        eprintln!("Re-resolve refused: {error:#}");
        return Ok(Outcome::Refused);
    }

    let mode = cli.mode();
    let checked = match mode {
        Mode::DryRun => cli
            .plans
            .first()
            .ok_or_else(|| report!("a dry run writes exactly one --plan file"))
            .and_then(|path| PlanFile::check(path))
            .map(|()| Vec::new()),
        Mode::Execute => outbound::read_plans(&cli.plans)
            .and_then(|plans| core::merge_plans(plans, &ResolverRules)),
    };
    let changes = match checked {
        Ok(changes) => changes,
        Err(error) => {
            eprintln!("Re-resolve refused: {}", error.format_current_context());
            return Ok(Outcome::Refused);
        }
    };
    let target = match outbound::database_target(cli.env, mode, cli.tunnel_port).await {
        Ok(target) => target,
        Err(error) => {
            eprintln!("Re-resolve refused: {}", error.format_current_context());
            return Ok(Outcome::Refused);
        }
    };
    if cli.needs_confirmation()
        && !inbound::confirm(
            stdin.lock(),
            stderr.lock(),
            changes
                .iter()
                .filter(|change| change.new_name.is_some())
                .count(),
            changes
                .iter()
                .filter(|change| change.new_name.is_none())
                .count(),
            &target.host,
            target.tunnel.as_deref(),
        )
    {
        eprintln!("Re-resolve refused: confirmation was not received");
        return Ok(Outcome::Refused);
    }

    tracing::info!(
        host = target.host.as_str(),
        tunnel = target.tunnel.as_deref(),
        ?mode,
        "starting company name re-resolve"
    );
    let pool = outbound::connect(target.options).await?;
    let ended = match mode {
        Mode::DryRun => {
            if let Err(error) = outbound::ensure_replica(&pool).await {
                eprintln!("Re-resolve refused: {}", error.format_current_context());
                return Ok(Outcome::Refused);
            }
            let created = cli
                .plans
                .first()
                .ok_or_else(|| report!("a dry run writes exactly one --plan file"))
                .and_then(|path| PlanFile::create(path));
            let mut plan = match created {
                Ok(plan) => plan,
                Err(error) => {
                    eprintln!("Re-resolve refused: {}", error.format_current_context());
                    return Ok(Outcome::Refused);
                }
            };
            let resolver = UnfurlCompanyMetadataResolver::new(Arc::new(UnfurlServiceImpl::new(
                ReqwestUnfurlFetcher::new()
                    .map_err(|_| report!("could not build the website fetcher"))?,
            )));
            let options = DryRunOptions {
                after: cli.after,
                batch_size: cli.batch_size,
                max_batches: cli.max_batches,
                concurrency: NonZeroUsize::new(usize::from(cli.concurrency))
                    .unwrap_or(NonZeroUsize::MIN),
                per_second: NonZeroU16::new(cli.rate).unwrap_or(NonZeroU16::MIN),
                sample_size: usize::from(cli.sample),
            };
            let (summary, ended) = core::dry_run(
                &PgNamePages::new(pool),
                &resolver,
                &ResolverRules,
                &mut plan,
                &options,
                interrupted(),
            )
            .await;
            write(&cli, &inbound::Report::DryRun(&summary))?;
            ended
        }
        Mode::Execute => {
            let (summary, ended) =
                core::apply(&PgNameWriter::new(pool), &changes, cli.batch_size).await;
            write(&cli, &inbound::Report::Execute(&summary))?;
            ended
        }
    };
    Ok(match ended {
        Ended::Success => Outcome::Success,
        Ended::Failed => Outcome::Failed,
        Ended::Interrupted => Outcome::Interrupted,
    })
}

/// Completes on the first Ctrl-C; never, when the signal can't be watched.
async fn interrupted() {
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

fn write(cli: &Cli, report: &inbound::Report<'_>) -> Result<(), Report> {
    inbound::write_report(io::stdout().lock(), cli.json, report)
        .map_err(|_| report!("could not write the summary"))
}
