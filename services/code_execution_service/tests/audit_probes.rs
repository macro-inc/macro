//! The code-mode security audit's escape probes (`fs`, `net`, `run`, `dos`;
//! the local end-to-end suite's fixtures) through the Deno runtime on the
//! bubblewrap launcher: every probe ends `ERR`, and the flood ends at the
//! memory limit. Prints each program's results for review. Run inside the
//! service's container with `just code-sandbox-test`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use code_execution_core::*;
use code_execution_environment_core::{
    CheckReport, CheckRequest, ExecutionEnvironment, Frames, RunRequest, StartError,
};
use code_execution_outbound::deno::DenoEnvironment;
use code_execution_outbound::deno::launch::{Profile, runtime_files, write_check_types};
use code_execution_sandbox::launcher::{BwrapLauncher, SandboxConfig};
use tokio_util::sync::CancellationToken;

const FS: &str =
    include_str!("../../../crates/testing/local_e2e/tests/fixtures/code_execution/fs.ts");
const NET: &str =
    include_str!("../../../crates/testing/local_e2e/tests/fixtures/code_execution/net.ts");
const RUN: &str =
    include_str!("../../../crates/testing/local_e2e/tests/fixtures/code_execution/run.ts");
const DOS: &str =
    include_str!("../../../crates/testing/local_e2e/tests/fixtures/code_execution/dos.ts");

/// Runs without the type check: the probes call what the SDK's types hide.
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

async fn run(service: &ExecutionService, source: &str, host: &str) -> Outcome {
    let mut handle = service
        .execute(
            ExecuteRequest {
                source: source.into(),
                timeout_ms: 30_000,
                module: None,
                approved_methods: None,
            },
            RunEnvironment {
                token: "fixture-run-token".into(),
                endpoints: SdkEndpoints {
                    hosts: BTreeMap::from([("api".to_owned(), host.to_owned())]),
                    web_app_url: "https://app.example".into(),
                },
                ..RunEnvironment::default()
            },
        )
        .expect("admitted");
    loop {
        let event = handle.events.recv().await.expect("events");
        if let EventKind::Finished { outcome, .. } = event.kind {
            return outcome;
        }
    }
}

#[tokio::test]
#[ignore = "needs bwrap, user namespaces and a delegated cgroup (`just code-sandbox-test`)"]
async fn every_audit_probe_fails_in_the_sandbox() {
    let config = SandboxConfig {
        bwrap: "/usr/bin/bwrap".into(),
        deno: "/usr/local/bin/deno".into(),
        init: PathBuf::from(env!("CARGO_BIN_EXE_code_sandbox_init")),
        state_dir: "/run/code-execution".into(),
        cgroups: code_execution_sandbox::cgroup::SANDBOXES.into(),
        heap_mb: 128,
        pool: HashMap::from([(Profile::Attended, 2)]),
        uid_slots: true,
    };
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
    let launcher = BwrapLauncher::new(config, seccomp, runtime_files)
        .await
        .expect("a delegated cgroup and bwrap");
    let environment = DenoEnvironment::new(launcher.clone(), 128).expect("environment");
    let service = ExecutionService::new(Arc::new(Unchecked(environment)), Limits::default())
        .expect("service");
    // An SDK host nothing answers on: the probes test what's reachable, not it.
    let host = "http://127.0.0.1:9";
    let mut escaped = Vec::new();
    for (name, source) in [("fs", FS), ("net", NET), ("run", RUN)] {
        let outcome = run(&service, source, host).await;
        let Outcome::Succeeded { value } = outcome else {
            panic!("the {name} probes should finish: {outcome:?}");
        };
        let data = &value["data"];
        println!(
            "{name}: {}",
            serde_json::to_string_pretty(data).unwrap_or_default()
        );
        let probes = data["probes"].as_object().expect("probes");
        assert!(!probes.is_empty(), "{name} ran nothing");
        for (probe, outcome) in probes {
            let outcome = outcome.as_str().unwrap_or_default();
            if !outcome.starts_with("ERR") {
                escaped.push(format!("{name}/{probe}: {outcome}"));
            }
        }
    }
    assert!(escaped.is_empty(), "probes that got out: {escaped:#?}");
    let dos = run(&service, DOS, host).await;
    println!("dos: {dos:?}");
    assert!(
        matches!(&dos, Outcome::Failed { error } if error.code == FailureCode::Limit && error.message.contains("memory")),
        "{dos:?}"
    );
    let after = run(&service, "export async function main() { return 1 }", host).await;
    assert!(matches!(after, Outcome::Succeeded { .. }), "{after:?}");
    service.shutdown().await;
    launcher.shutdown().await;
}
