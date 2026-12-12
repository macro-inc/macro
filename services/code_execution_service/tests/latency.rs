//! Run latency through the bubblewrap launcher, warm (from the pool) and
//! cold (pool empty): a trivial program from `execute` to its finish, the
//! numbers the benchmark (artifact 26a3KPDBeA) compared. Also type-check
//! latency with an empty Deno cache and with the warmed template. Prints
//! p50/p95; asserts only that warm beats cold. Run inside the service's
//! container with `just code-sandbox-test latency -- --nocapture`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use code_execution_core::*;
use code_execution_environment_core::{
    CheckReport, CheckRequest, ExecutionEnvironment, Frames, RunRequest, StartError,
};
use code_execution_outbound::deno::DenoEnvironment;
use code_execution_outbound::deno::launch::{Profile, runtime_files, write_check_types};
use code_execution_sandbox::launcher::{BwrapLauncher, SandboxConfig};
use tokio_util::sync::CancellationToken;

struct Unchecked<E>(E);

#[async_trait::async_trait]
impl<E: ExecutionEnvironment> ExecutionEnvironment for Unchecked<E> {
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        self.0.run(request, cancel).await
    }
    async fn check(&self, _request: CheckRequest) -> Result<CheckReport, CheckError> {
        Ok(CheckReport {
            diagnostics: Vec::new(),
            fingerprint: "unchecked".into(),
        })
    }
}

fn sandbox_config(warm: usize) -> SandboxConfig {
    SandboxConfig {
        bwrap: "/usr/bin/bwrap".into(),
        deno: "/usr/local/bin/deno".into(),
        init: PathBuf::from(env!("CARGO_BIN_EXE_code_sandbox_init")),
        state_dir: "/run/code-execution".into(),
        cgroups: code_execution_sandbox::cgroup::SANDBOXES.into(),
        heap_mb: 128,
        pool: HashMap::from([(Profile::Attended, warm)]),
        uid_slots: true,
    }
}

async fn measure(warm: usize, runs: usize, pause: Duration) -> Vec<Duration> {
    let launcher = launcher(warm).await;
    let environment = DenoEnvironment::new(launcher.clone(), 128).expect("environment");
    let service = ExecutionService::new(Arc::new(Unchecked(environment)), Limits::default())
        .expect("service");
    // Let the pool fill.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let mut times = Vec::new();
    for _ in 0..runs {
        let started = Instant::now();
        let mut handle = service
            .execute(
                ExecuteRequest {
                    source: "export async function main() { return 1 }".into(),
                    timeout_ms: 30_000,
                    module: None,
                    approved_methods: None,
                },
                RunEnvironment::default(),
            )
            .expect("admitted");
        loop {
            let event = handle.events.recv().await.expect("events");
            if let EventKind::Finished { outcome, .. } = event.kind {
                assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
                break;
            }
        }
        times.push(started.elapsed());
        // Bench-style spacing, so refills keep up as at realistic rates.
        tokio::time::sleep(pause).await;
    }
    service.shutdown().await;
    launcher.shutdown().await;
    times.sort();
    times
}

async fn launcher(warm: usize) -> BwrapLauncher {
    let config = sandbox_config(warm);
    std::fs::create_dir_all(config.types_dir()).expect("types dir");
    write_check_types(&config.types_dir()).expect("declarations");
    // The service's own filter, as its `main` installs it: bwrap must work
    // under it.
    static GUARD: std::sync::Once = std::sync::Once::new();
    GUARD.call_once(|| {
        code_execution_sandbox::confine::UidGuard::new()
            .and_then(code_execution_sandbox::confine::UidGuard::install)
            .expect("the service's uid guard");
    });
    let seccomp = code_execution_sandbox::seccomp::compile().expect("seccomp");
    BwrapLauncher::new(config, seccomp, runtime_files)
        .await
        .expect("launcher")
}

/// `checks` type checks of distinct small programs (so none is a repeat
/// Deno's check cache answers outright), cold and then from the warmed
/// template, alternating so machine load hits both alike.
async fn measure_checks(checks: usize) -> (Vec<Duration>, Vec<Duration>) {
    let cold_launcher = launcher(0).await;
    let cold = DenoEnvironment::new(cold_launcher.clone(), 128).expect("environment");
    let warm_launcher = launcher(0).await;
    let warm = DenoEnvironment::new(warm_launcher.clone(), 128).expect("environment");
    let bytes = warm_launcher
        .warm_check_cache(async {
            let report = warm
                .check(warmup_check_request())
                .await
                .map_err(|error| rootcause::report!("{error}"))?;
            assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
            Ok(())
        })
        .await
        .expect("warmed");
    println!("check cache template: {bytes} bytes");
    let mut times = (Vec::new(), Vec::new());
    for index in 0..checks {
        for (environment, into) in [(&cold, &mut times.0), (&warm, &mut times.1)] {
            let mut request = warmup_check_request();
            request.files[0]
                .source
                .push_str(&format!("export const n{index} = {index};\n"));
            let started = Instant::now();
            let report = environment.check(request).await.expect("checked");
            into.push(started.elapsed());
            assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
        }
    }
    cold.shutdown().await;
    warm.shutdown().await;
    cold_launcher.shutdown().await;
    warm_launcher.shutdown().await;
    times.0.sort();
    times.1.sort();
    times
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn check_latency_cold_and_warm_cache() {
    let (cold, warm) = measure_checks(12).await;
    println!(
        "check latency: cold cache p50 {:?} p95 {:?}; warm cache p50 {:?} p95 {:?}",
        percentile(&cold, 50),
        percentile(&cold, 95),
        percentile(&warm, 50),
        percentile(&warm, 95)
    );
    assert!(percentile(&warm, 50) < percentile(&cold, 50));
}

fn percentile(times: &[Duration], p: usize) -> Duration {
    times[(times.len() * p / 100).min(times.len() - 1)]
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn latency_warm_and_cold() {
    let warm = measure(8, 40, Duration::from_millis(250)).await;
    let cold = measure(0, 20, Duration::from_millis(50)).await;
    println!(
        "latency: warm p50 {:?} p95 {:?}; cold p50 {:?} p95 {:?}",
        percentile(&warm, 50),
        percentile(&warm, 95),
        percentile(&cold, 50),
        percentile(&cold, 95)
    );
    assert!(percentile(&warm, 50) < percentile(&cold, 50));
}
