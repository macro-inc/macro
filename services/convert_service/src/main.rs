#![recursion_limit = "256"]
use crate::api::context::{ApiContext, AuthorizationService};
use anyhow::Context;
use config::{Config, Environment};
use macro_entrypoint::{MacroEntrypoint, shutdown_signal};
use process::runner::run_worker;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_outbound::NoopMacroAuthJwtValidator,
    macro_authorization_outbound::PgUserApiKeyAuthorizationRepo,
    macro_authorization_outbound::PgUserApiKeyAuthorizer,
};

mod api;
mod config;
mod docx_files;
mod model;
mod process;
mod utils;

/// Smoke-tests LibreOfficeKit by forking a child process that initializes LOK.
/// Fails fast at startup if the LOK shared libraries cannot be loaded.
fn smoke_test_lok(lok_path: &str) -> anyhow::Result<()> {
    use nix::unistd::{ForkResult, fork};

    tracing::info!("running LOK smoke test");

    match unsafe { fork() } {
        Ok(ForkResult::Parent { child }) => {
            let status = nix::sys::wait::waitpid(child, None)
                .context("failed to wait for LOK smoke test child")?;
            match status {
                nix::sys::wait::WaitStatus::Exited(_, 0) => {
                    tracing::info!("LOK smoke test passed");
                    Ok(())
                }
                _ => {
                    anyhow::bail!("LOK smoke test failed with status: {:?}", status);
                }
            }
        }
        Ok(ForkResult::Child) => unsafe {
            std::env::set_var("SAL_LOG", "");
            let result = rs_libreoffice_bindings::Office::new(lok_path);
            match result {
                Ok(office) => {
                    drop(office);
                    nix::libc::exit(0);
                }
                Err(e) => {
                    eprintln!("LOK smoke test: failed to initialize LibreOfficeKit: {e}");
                    nix::libc::exit(1);
                }
            }
        },
        Err(e) => {
            anyhow::bail!("LOK smoke test fork failed: {e}");
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let env = Environment::new_or_prod();
    MacroEntrypoint::new(env).init();

    // Parse our configuration from the environment.
    let config = Config::from_env().context("expected to be able to generate config")?;

    smoke_test_lok(&config.lok_path)?;

    let aws_config = macro_aws_config::get_macro_aws_config().await;

    let db = PgPoolOptions::new()
        .min_connections(1)
        .max_connections(5)
        .connect(&config.database_url)
        .await
        .context("could not connect to db")?;

    let authorization_state = MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
        NoopMacroAuthJwtValidator, // we only have internal calls in this service.
        InternalAuthConfig {
            api_key: config.internal_api_key.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        PgUserApiKeyAuthorizer::new(PgUserApiKeyAuthorizationRepo::new(db.clone())),
    )));

    tracing::trace!("initialized config");

    let queue_aws_config = macro_aws_config::get_macro_aws_config().await;

    let s3_client = s3_client::S3::new(macro_aws_config::s3_client().await);
    tracing::trace!("initialized s3 client");

    let convert_queue = macro_queues::ConvertQueue::new();
    let sqs_client = sqs_client::SQS::new(aws_sdk_sqs::Client::new(&queue_aws_config))
        .convert_queue(&convert_queue);
    tracing::trace!("initialized sqs client");

    // On shutdown the worker stops receiving and the HTTP server stops
    // accepting, and the process exits once the conversions both started have
    // finished, so a scale-in or deploy does not leave their messages to wait
    // out the visibility timeout. The worker and its conversions run on
    // `tasks`.
    let shutdown = CancellationToken::new();
    let tasks = TaskTracker::new();

    if !cfg!(feature = "disable_worker") {
        let sqs_client = aws_sdk_sqs::Client::new(&queue_aws_config);
        let sqs_worker = sqs_worker::SQSWorker::new(
            sqs_client,
            convert_queue.to_string(),
            config.queue_max_messages,
            config.queue_wait_time_seconds,
        );
        let s3_client = s3_client.clone();
        let lambda_client = lambda_client::Lambda::new(aws_sdk_lambda::Client::new(&aws_config));

        anyhow::ensure!(
            (1..=10).contains(&config.queue_max_messages),
            "QUEUE_MAX_MESSAGES should be from 1 to 10, the most one SQS receive returns"
        );
        let slots = usize::try_from(config.queue_max_messages)
            .context("QUEUE_MAX_MESSAGES should not be negative")?;

        tasks.spawn(run_worker(
            sqs_worker,
            s3_client,
            lambda_client,
            db.clone(),
            slots,
            shutdown.clone(),
            tasks.clone(),
        ));
    }

    tokio::spawn({
        let shutdown = shutdown.clone();
        async move {
            shutdown_signal().await;
            shutdown.cancel();
        }
    });

    let served = api::setup_and_serve(
        ApiContext {
            db,
            s3_client,
            authorization_state,
            sqs_client: Arc::new(sqs_client),
            config: Arc::new(config),
        },
        shutdown.clone(),
    )
    .await;
    shutdown.cancel();

    tasks.close();
    tracing::info!(
        running = tasks.len(),
        "waiting for the worker and its conversions"
    );
    tasks.wait().await;
    tracing::info!("conversions finished");

    served
}
