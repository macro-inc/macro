//! Preview or queue historical orphaned email attachment documents.

use std::io::{self, IsTerminal as _};
use std::process::ExitCode;

use clap::Parser;
use documents_core::released_attachments::orphans::{
    OrphanedAttachmentScan, ScanProgress, ScanProgressStore as _,
};
use documents_outbound::{
    pg_released_attachments::PgReleasedAttachmentRepo,
    scan_state_file::{ScanStateFile, ScanStateFileError},
};
use tracing_subscriber::{EnvFilter, util::SubscriberInitExt as _};

mod inbound;
mod outbound;

use inbound::{Cli, Outcome};
use outbound::Target;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let filter = EnvFilter::builder()
        .with_default_directive(tracing::Level::INFO.into())
        .from_env_lossy();
    outbound::subscriber(filter, io::stderr).init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("Orphaned attachment scan failed: {error:#}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<Outcome> {
    let stdin = io::stdin();
    let stderr = io::stderr();
    if let Err(error) = cli.preflight(
        stdin.is_terminal(),
        stderr.is_terminal(),
        std::env::vars_os().map(|(key, _)| key),
    ) {
        eprintln!("Orphaned attachment scan refused: {error}");
        return Ok(Outcome::Refused);
    }

    let target = Target::new(cli.env.into())?;
    let environment = target.environment;
    let state_file = ScanStateFile::new(cli.state_file.clone(), environment.to_string());
    let saved = match state_file.load() {
        Ok(saved) => saved,
        Err(error) => {
            eprintln!("Orphaned attachment scan refused: {error}");
            return Ok(Outcome::Refused);
        }
    };
    if let Some(saved) = &saved
        && saved.apply != cli.apply
    {
        eprintln!(
            "Orphaned attachment scan refused: {} holds a {} scan. Use another --state-file.",
            cli.state_file.display(),
            inbound::mode(saved.apply)
        );
        return Ok(Outcome::Refused);
    }
    if let Some(progress) = &saved
        && progress.finished
        && cli.after.is_none()
    {
        inbound::write_summary(io::stdout().lock(), progress, cli.json)?;
        return Ok(Outcome::Success);
    }

    let db_options = target.database_options(cli.apply).await?;
    if cli.apply {
        let host = db_options.get_host();
        if cli.yes {
            inbound::write_apply_target(stderr.lock(), environment, host)?;
        } else if !inbound::confirm(stdin.lock(), stderr.lock(), environment, host) {
            eprintln!("Orphaned attachment scan refused: confirmation was not received");
            return Ok(Outcome::Refused);
        }
    }

    // Another scan could have advanced or claimed the file during target
    // resolution and confirmation. Recheck the checkpoint under the lock.
    let _checkpoint_lock = match state_file.try_lock() {
        Ok(lock) => lock,
        Err(error @ ScanStateFileError::InUse(_)) => {
            eprintln!("Orphaned attachment scan refused: {error}");
            return Ok(Outcome::Refused);
        }
        Err(error) => return Err(error.into()),
    };
    match state_file.load() {
        Ok(current) if current == saved => {}
        Ok(_) => {
            eprintln!("Orphaned attachment scan refused: the checkpoint changed during preflight");
            return Ok(Outcome::Refused);
        }
        Err(error) => {
            eprintln!("Orphaned attachment scan refused: {error}");
            return Ok(Outcome::Refused);
        }
    }
    let options = cli.options();
    let restarting = cli.after.is_some();
    let progress = match (cli.after, saved) {
        (Some(after), _) => ScanProgress::start(cli.apply, Some(after)),
        (None, Some(saved)) => saved,
        (None, None) => ScanProgress::start(cli.apply, None),
    };

    if !cli.apply {
        tracing::info!(
            env = %environment,
            database = db_options.get_host(),
            queue = outbound::QUEUE,
            "starting orphaned attachment preview"
        );
    }
    if restarting || cli.apply {
        // Persist an explicit restart for retries and verify that an apply
        // can replace its checkpoint before it queues the first batch.
        state_file.save(&progress).await?;
    }
    let pool = outbound::connect(db_options).await?;
    let scan = OrphanedAttachmentScan::new(PgReleasedAttachmentRepo::new(pool), state_file);
    match scan.run(options, progress).await {
        Ok(done) => {
            inbound::write_summary(io::stdout().lock(), &done, cli.json)?;
            Ok(Outcome::Success)
        }
        Err(stopped) => {
            eprintln!(
                "{stopped}. Rerun with --env {environment} and the same mode and --state-file to resume."
            );
            inbound::write_summary(io::stdout().lock(), &stopped.progress, cli.json)?;
            Ok(Outcome::Failed)
        }
    }
}
