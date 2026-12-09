//! Local-only CLI for piping stdin lines onto a local Redis + PostgreSQL stream.

mod core;
mod inbound;
mod outbound;

use std::{io, process::ExitCode};

use clap::Parser;
use rootcause::Report;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::{
    core::{EnvUrls, ResolvedTargetUrls},
    inbound::{Cli, Outcome},
    outbound::RedisPostgresSink,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    outbound::subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::WARN.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    let mut stderr = io::stderr().lock();
    match run(cli, io::stdin().lock(), io::stdout().lock(), &mut stderr).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            let _ = inbound::write_error(&mut stderr, &error);
            Outcome::Failed.into()
        }
    }
}

async fn run(
    cli: Cli,
    stdin: impl io::BufRead,
    stdout: impl io::Write,
    stderr: &mut impl io::Write,
) -> Result<Outcome, Report> {
    if cli.needs_cleanup_approval() {
        inbound::write_refusal(stderr, &core::TargetRefusal::CleanupRequiresYes)?;
        return Ok(Outcome::Refused);
    }

    if let Err(refusal) = core::validate_process_overrides(std::env::vars_os().map(|(key, _)| key))
    {
        inbound::write_refusal(stderr, &refusal)?;
        return Ok(Outcome::Refused);
    }

    let env_urls = match read_fallback_env_urls(&cli) {
        Ok(env_urls) => env_urls,
        Err(refusal) => {
            inbound::write_refusal(stderr, &refusal)?;
            return Ok(Outcome::Refused);
        }
    };

    let ResolvedTargetUrls {
        redis_url,
        database_url,
    } = core::resolve_raw_target_urls(
        cli.redis_url.as_deref(),
        cli.database_url.as_deref(),
        &env_urls,
    );

    let redis_target = match core::parse_local_redis_url(&redis_url) {
        Ok(target) => target,
        Err(refusal) => {
            inbound::write_refusal(stderr, &refusal)?;
            return Ok(Outcome::Refused);
        }
    };

    let postgres_target = match core::parse_local_postgres_url(&database_url) {
        Ok(target) => target,
        Err(refusal) => {
            inbound::write_refusal(stderr, &refusal)?;
            return Ok(Outcome::Refused);
        }
    };

    let stream_id = cli.stream_id();
    tracing::info!(
        stream = %stream_id,
        redis_host = %redis_target.host(),
        redis_port = redis_target.port(),
        redis_db = redis_target.db(),
        pg_host = %postgres_target.host(),
        pg_port = postgres_target.port(),
        pg_database = %postgres_target.database(),
        cleanup = cli.cleanup,
        "connecting to local stream stores"
    );

    let sink = RedisPostgresSink::connect(&redis_target, &postgres_target).await?;
    let summary = core::stream_lines(stdin, &sink, &stream_id, cli.cleanup).await?;
    inbound::write_summary(stdout, cli.json, &summary)?;
    Ok(Outcome::Success)
}

fn read_fallback_env_urls(cli: &Cli) -> Result<EnvUrls, core::TargetRefusal> {
    let redis_url = if cli.redis_url.is_none() {
        outbound::read_optional_env_var("REDIS_URL")?
    } else {
        None
    };

    let dburl = if cli.redis_url.is_none() && redis_url.is_none() {
        outbound::read_optional_env_var("DBURL")?
    } else {
        None
    };

    let database_url = if cli.database_url.is_none() {
        outbound::read_optional_env_var("DATABASE_URL")?
    } else {
        None
    };

    Ok(EnvUrls {
        redis_url,
        dburl,
        database_url,
    })
}
