#![deny(missing_docs)]
//! The Seed CLI to populate local Macro stacks and `@macro-test.com` Gmail fixtures.

mod config;
mod core;
mod entity;
mod inbound;
mod outbound;
mod service;

use std::io::{self, IsTerminal as _};
use std::process::ExitCode;

use anyhow::Context;
use clap::Parser;
use fusionauth::FusionAuthClient;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::config::{DocContentClients, EnvVars, SeedCliContext};
use crate::core::target::resolve_stack_target;
use crate::entity::EntityCommand;
use crate::inbound::{Cli, Outcome, confirm_mutation};
use crate::service::{auth::Auth, db::Db, s3::S3};

/// Entrypoint for `seed_cli`.
#[tokio::main]
pub async fn main() -> ExitCode {
    let cli = Cli::parse();
    let _ = dotenvy::dotenv();

    outbound::telemetry::subscriber(outbound::telemetry::default_env_filter(), io::stderr).init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("seed_cli failed: {error:#}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<Outcome> {
    let stdin = io::stdin();
    let stderr = io::stderr();
    let interactive = stdin.is_terminal() && stderr.is_terminal();

    // Commands that do not touch the local MacroDB / stack runtime dispatch
    // before loading stack env vars or opening database connections.
    if let EntityCommand::Gmail(args) = cli.command {
        if let Some((action, target)) = args.mutation_prompt() {
            let mut input = stdin.lock();
            let mut diagnostics = stderr.lock();
            if !confirm_mutation(
                cli.yes,
                interactive,
                &mut input,
                &mut diagnostics,
                &action,
                &target,
            ) {
                return Ok(Outcome::Refused);
            }
        }
        args.execute().await?;
        return Ok(Outcome::Success);
    }

    if let Some(local_result) = cli.command.try_execute_offline() {
        local_result?;
        return Ok(Outcome::Success);
    }

    let env_vars = EnvVars::new()?;
    let raw_config = env_vars.to_raw_stack_config();
    let target = match resolve_stack_target(&raw_config, cli.command.scenario_guard()) {
        Ok(target) => target,
        Err(refusal) => {
            eprintln!("{refusal}");
            return Ok(Outcome::Refused);
        }
    };

    if let Some(action) = cli.command.mutation_action() {
        let mut input = stdin.lock();
        let mut diagnostics = stderr.lock();
        if !confirm_mutation(
            cli.yes,
            interactive,
            &mut input,
            &mut diagnostics,
            &action,
            &target.target_summary(),
        ) {
            return Ok(Outcome::Refused);
        }
    }

    tracing::trace!(target = %target.target_summary(), "initializing");
    cli.command
        .pre_connect(target.database_url.as_str())
        .await?;

    let db = PgPoolOptions::new()
        .min_connections(1)
        .max_connections(95)
        .connect(target.database_url.as_str())
        .await
        .context("could not connect to db")?;
    tracing::trace!("initialized db");

    let fusionauth_client = FusionAuthClient::new(
        env_vars.fusionauth_api_key_secret_key.to_string(),
        env_vars.fusionauth_client_id.to_string(),
        env_vars.fusionauth_client_secret_key.to_string(),
        target
            .fusionauth_base_url
            .as_str()
            .trim_end_matches('/')
            .to_owned(),
        String::new(), // NOTE: Not needed. Oauth redirect uri
        String::new(), // NOTE: Not needed. Google Client id
        String::new(), // NOTE: Not needed. Google client secret
    );
    tracing::trace!("initialized fusionauth client");

    let s3_config = aws_sdk_s3::config::Builder::from(
        &macro_aws_config::local_aws_config(target.local_aws_url.as_str().trim_end_matches('/'))
            .await,
    )
    .force_path_style(true)
    .build();

    let context = SeedCliContext {
        db: Db::new(db),
        fusionauth_client: Auth::new(fusionauth_client),
        s3: S3::new(
            &env_vars.document_storage_bucket,
            aws_sdk_s3::Client::from_conf(s3_config),
        ),
        doc_content: DocContentClients::from_resolved(&target),
        proxy_port: target.proxy_port,
    };

    cli.command.execute(context).await?;
    Ok(Outcome::Success)
}
