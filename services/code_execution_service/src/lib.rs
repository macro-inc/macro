//! The code execution service: runs every code-mode program for the agent
//! harness, each in a single-use bubblewrap sandbox (`code_execution_sandbox`),
//! behind mTLS gRPC that only the harness may call. See `AGENTS.md` and
//! `docs/architecture/code-execution.md`.

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use code_execution_environment_core::ExecutionEnvironment;
use code_execution_outbound::deno::DenoEnvironment;
use code_execution_outbound::deno::launch::{runtime_files, write_check_types};
use code_execution_sandbox::capacity::{CHECK_CONCURRENCY, CHECK_QUEUE, Capacity, max_runs};
use code_execution_sandbox::launcher::BwrapLauncher;
use macro_rpc::server::ServerBuilder;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

pub mod config;
pub mod doppler_bootstrap;
mod endpoint_guard;
mod health;
mod self_test;

/// Longest shutdown waits for runs in flight (a run's deadline is 30 s).
const DRAIN_TIMEOUT: Duration = Duration::from_secs(40);

/// Start the service and serve until SIGTERM.
pub fn run() -> impl Future<Output = Result<(), rootcause::Report>> {
    serve()
}

async fn serve() -> Result<(), rootcause::Report> {
    let credentials = macro_rpc::tls::InternalRpcCredentials::load()?;
    // Reported for as long as the process runs.
    let _certificate_expiry =
        macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)?;
    let config = macro_config::ConfigLoader::load::<config::Config>()?;
    // The SDK hosts every run must name: computed here as the harness does.
    let endpoints = code_execution_core::sdk_endpoints()?;
    let sandbox_config = config::sandbox_config()?;
    // The entrypoint caps the sandboxes' aggregate memory; "max" is no cap.
    let sandbox_memory = std::fs::read_to_string(sandbox_config.cgroups.join("memory.max"))?
        .trim()
        .parse::<u64>()
        .ok();
    let max_runs = max_runs(sandbox_memory);
    let types_dir = sandbox_config.types_dir();
    std::fs::create_dir_all(&types_dir)?;
    let fingerprint = write_check_types(&types_dir)?;
    let seccomp = code_execution_sandbox::seccomp::compile()?;
    tracing::info!(
        unknown_syscalls = seccomp.unknown.len(),
        sdk_fingerprint = %fingerprint,
        max_runs,
        "compiled the sandbox seccomp filter and wrote the check declarations"
    );
    let launcher = BwrapLauncher::new(sandbox_config, seccomp, runtime_files).await?;
    let deno = Arc::new(DenoEnvironment::new(launcher.clone(), config::HEAP_MB)?);
    let guarded: Arc<dyn ExecutionEnvironment> = Arc::new(endpoint_guard::EndpointGuard::new(
        Arc::clone(&deno) as Arc<dyn ExecutionEnvironment>,
        endpoints.clone(),
    ));
    let environment: Arc<dyn ExecutionEnvironment> = Arc::new(Capacity::new(
        guarded,
        max_runs,
        CHECK_CONCURRENCY,
        CHECK_QUEUE,
    ));

    let health = health::Health::new(launcher.clone());
    let health_listener = tokio::net::TcpListener::bind(SocketAddr::from((
        Ipv4Addr::UNSPECIFIED,
        config::HEALTH_PORT,
    )))
    .await?;
    let health_router = health.router();
    let health_server =
        tokio::spawn(async move { axum::serve(health_listener, health_router).await });

    warm_check_cache(&launcher, deno.as_ref()).await;
    self_test::run(
        &launcher,
        environment.as_ref(),
        &endpoints,
        config.environment,
    )
    .await?;

    let tls = macro_rpc::tls::server_config(
        &credentials.ca_bundle_pem,
        &credentials.certificate_pem,
        &credentials.private_key_pem,
    )?;
    let server = code_execution_rpc::server::router(
        ServerBuilder::new(code_execution_rpc::server::settings()),
        environment,
        code_execution_rpc::caller::policy(),
    )
    .build()
    .await?;
    let rpc_listener =
        tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, config::RPC_PORT)))
            .await?;
    let tasks = TaskTracker::new();
    let stop = CancellationToken::new();
    tasks.spawn(server.serve_tls(rpc_listener, Arc::new(tls), tasks.clone(), stop.clone()));
    tasks.close();
    health.set_ready();
    tracing::info!(
        landlock_abi = ?launcher.landlock_abi(),
        port = config::RPC_PORT,
        "the code execution service is ready"
    );

    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    terminate.recv().await;
    tracing::info!("draining the code execution service");
    stop.cancel();
    if tokio::time::timeout(DRAIN_TIMEOUT, tasks.wait())
        .await
        .is_err()
    {
        tracing::warn!(
            timeout_seconds = DRAIN_TIMEOUT.as_secs(),
            "runs were still draining"
        );
    }
    deno.shutdown().await;
    launcher.shutdown().await;
    health_server.abort();
    Ok(())
}

/// Warm the checker's cache with one check before serving, so the first and
/// every later check start from a warm `DENO_DIR`. Checks still work cold
/// if this fails.
async fn warm_check_cache(launcher: &BwrapLauncher, deno: &DenoEnvironment<BwrapLauncher>) {
    let span = tracing::info_span!(
        "code_execution.check_cache.warm",
        bytes = tracing::field::Empty,
        outcome = tracing::field::Empty
    );
    async {
        let warmed = launcher
            .warm_check_cache(async {
                let report = deno
                    .check(code_execution_core::warmup_check_request())
                    .await
                    .map_err(|error| rootcause::report!("the warm-up check failed: {error}"))?;
                if report.diagnostics.is_empty() {
                    Ok(())
                } else {
                    Err(rootcause::report!(
                        "the warm-up program has type errors: {:?}",
                        report.diagnostics
                    ))
                }
            })
            .await;
        let span = tracing::Span::current();
        match warmed {
            Ok(bytes) => {
                span.record("bytes", bytes);
                span.record("outcome", "warm");
                tracing::info!(bytes, "warmed the type checker's cache");
            }
            Err(error) => {
                span.record("outcome", "cold");
                tracing::error!(error = ?error, "type checks start cold: warming their cache failed");
            }
        }
    }
    .instrument(span)
    .await;
}
