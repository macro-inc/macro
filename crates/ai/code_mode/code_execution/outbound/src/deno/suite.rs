//! The runtime's process-boundary behaviours as one suite any [`Launcher`]
//! runs: what a launcher must not change (permissions, egress, limits,
//! deadlines, cancellation, redaction, profiles). This crate runs it through
//! [`super::DirectLauncher`]; the code execution service runs it through its
//! bubblewrap launcher (`just code-sandbox-test`). Feature `test-suite`.

use super::DenoEnvironment;
use super::launch::Launcher;
use code_execution_core::*;
use code_execution_environment_core::{
    CheckReport, CheckRequest, ExecutionEnvironment, Frames, RunRequest, SourceFile, StartError,
    Unattended,
};
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// The heap every case's environment gets, as the launcher was told.
pub const HEAP_MB: u32 = 128;

/// Run every case, each over a fresh launcher from `make`. Panics on the
/// first case that fails, naming it.
pub async fn run<L, F, Fut>(make: F)
where
    L: Launcher,
    F: Fn() -> Fut,
    Fut: Future<Output = L>,
{
    eprintln!("suite: logs_and_result");
    logs_and_result(make().await).await;
    eprintln!("suite: ambient_io_is_denied");
    ambient_io_is_denied(make().await).await;
    eprintln!("suite: no_network_but_fetch");
    no_network_but_fetch(make().await).await;
    eprintln!("suite: sdk_requests_are_marked_outside_the_realm");
    sdk_requests_are_marked_outside_the_realm(make().await).await;
    eprintln!("suite: times_out_and_cancels");
    times_out_and_cancels(make().await).await;
    eprintln!("suite: the_cpu_limit_stops_a_busy_program");
    the_cpu_limit_stops_a_busy_program(make().await).await;
    eprintln!("suite: a_full_heap_is_out_of_memory");
    a_full_heap_is_out_of_memory(make().await).await;
    eprintln!("suite: the_token_is_redacted");
    the_token_is_redacted(make().await).await;
    eprintln!("suite: an_unattended_program_gets_its_arguments");
    an_unattended_program_gets_its_arguments(make().await).await;
    eprintln!("suite: a_program_calls_its_module");
    a_program_calls_its_module(make().await).await;
    eprintln!("suite: a_gated_run_is_audited");
    a_gated_run_is_audited(make().await).await;
    eprintln!("suite: checks_report_diagnostics");
    checks_report_diagnostics(make().await).await;
}

/// Passes every check, so cases reach the process with any source.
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

fn service<L: Launcher>(launcher: L, limits: Limits) -> ExecutionService {
    let environment = DenoEnvironment::new(launcher, HEAP_MB).expect("environment");
    ExecutionService::new(Arc::new(Unchecked(environment)), limits).expect("service")
}

async fn collect(
    mut handle: ExecutionHandle,
) -> (Vec<ExecutionEvent>, Outcome, Option<MethodAudit>) {
    let mut events = Vec::new();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(40), handle.events.recv())
            .await
            .expect("an event in time")
            .expect("the run's events");
        if let EventKind::Finished { outcome, audit } = event.kind {
            return (events, outcome, audit);
        }
        events.push(event);
    }
}

async fn execute(
    service: &ExecutionService,
    request: ExecuteRequest,
    environment: RunEnvironment,
) -> (Vec<ExecutionEvent>, Outcome, Option<MethodAudit>) {
    collect(service.execute(request, environment).expect("admitted")).await
}

fn request(source: &str, timeout_ms: u64) -> ExecuteRequest {
    ExecuteRequest {
        source: source.into(),
        timeout_ms,
        module: None,
        approved_methods: None,
    }
}

async fn run_source(service: &ExecutionService, source: &str, timeout_ms: u64) -> Outcome {
    execute(
        service,
        request(source, timeout_ms),
        RunEnvironment::default(),
    )
    .await
    .1
}

fn succeeded(outcome: Outcome) -> serde_json::Value {
    match outcome {
        Outcome::Succeeded { value } => value,
        other => panic!("{other:?}"),
    }
}

/// One HTTP host on loopback: answers `{}` to each request and keeps its
/// request heads.
async fn recording_host() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let host = format!("http://{}", listener.local_addr().expect("address"));
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let kept = Arc::clone(&kept);
            tokio::spawn(async move {
                let mut bytes = Vec::new();
                let mut buffer = [0; 4096];
                while !bytes.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(count) => bytes.extend_from_slice(&buffer[..count]),
                    }
                }
                if let Ok(mut kept) = kept.lock() {
                    kept.push(String::from_utf8_lossy(&bytes).into_owned());
                }
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                    .await;
            });
        }
    });
    (host, seen)
}

fn with_hosts(hosts: &[(&str, &str)]) -> RunEnvironment {
    RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts: hosts
                .iter()
                .map(|(name, url)| ((*name).to_owned(), (*url).to_owned()))
                .collect::<BTreeMap<_, _>>(),
            ..SdkEndpoints::default()
        },
        ..RunEnvironment::default()
    }
}

async fn logs_and_result<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let (events, outcome, _) = execute(
        &service,
        request(
            "export async function main() { console.log('working'); await Promise.resolve(); return 6 * 7; }",
            10_000,
        ),
        RunEnvironment::default(),
    )
    .await;
    assert_eq!(succeeded(outcome), 42);
    assert!(events.iter().any(
        |event| matches!(&event.kind, EventKind::Log { message, .. } if message == "working")
    ));
    service.shutdown().await;
}

async fn ambient_io_is_denied<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    for body in [
        "return Deno.env.get('PATH');",
        "return Deno.readTextFile('/etc/passwd');",
        "await Deno.writeTextFile('/tmp/macro-code-execution-forbidden', 'bad');",
        "return new Deno.Command('/bin/true').output();",
        "const fs = await import('node:fs'); return fs.readFileSync('/etc/passwd', 'utf8');",
        "return await import('https://example.com/module.js');",
        "return await import('npm:lodash');",
    ] {
        let source = format!("export async function main() {{ {body} }}");
        let outcome = run_source(&service, &source, 10_000).await;
        assert!(
            matches!(outcome, Outcome::Failed { .. }),
            "allowed forbidden source: {source}: {outcome:?}"
        );
    }
    service.shutdown().await;
}

async fn no_network_but_fetch<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    for body in [
        "const c = await Deno.connect({hostname: '1.1.1.1', port: 443}); c.close();",
        "await fetch('http://169.254.169.254/latest/meta-data/');",
        "await fetch('https://example.com/');",
    ] {
        let source = format!("export async function main() {{ {body} return 'reached'; }}");
        let outcome = run_source(&service, &source, 10_000).await;
        assert!(
            matches!(outcome, Outcome::Failed { .. }),
            "reached the network: {source}: {outcome:?}"
        );
    }
    service.shutdown().await;
}

async fn sdk_requests_are_marked_outside_the_realm<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let (host, seen) = recording_host().await;
    let source = r#"
export async function main({hosts}) {
  Headers.prototype.set = function () {};
  const response = await fetch(`${hosts.cognition}/marked?x=1`, {
    headers: {"x-macro-code-execution": "0", traceparent: "00-forged-forged-01"},
  });
  return {status: response.status};
}
"#;
    let (_, outcome, _) = execute(
        &service,
        request(source, 10_000),
        with_hosts(&[("cognition", &host)]),
    )
    .await;
    assert_eq!(succeeded(outcome), serde_json::json!({"status": 200}));
    let seen = seen.lock().map(|seen| seen.clone()).unwrap_or_default();
    let head = seen
        .first()
        .expect("the host was reached")
        .to_ascii_lowercase();
    assert!(head.starts_with("get /marked?x=1 "), "{head}");
    assert!(head.contains("x-macro-code-execution: 1"), "{head}");
    assert!(!head.contains("forged"), "{head}");
    service.shutdown().await;
}

async fn times_out_and_cancels<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let outcome = run_source(
        &service,
        "export function main() { while (true) {} }",
        1_000,
    )
    .await;
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    let mut handle = service
        .execute(
            request(
                "export function main() { console.log('ready'); while(true) {} }",
                20_000,
            ),
            RunEnvironment::default(),
        )
        .expect("admitted");
    while !matches!(
        handle.events.recv().await.expect("events").kind,
        EventKind::Log { .. }
    ) {}
    handle.cancellation.cancel();
    let (_, outcome, _) = collect(handle).await;
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
    service.shutdown().await;
}

async fn the_cpu_limit_stops_a_busy_program<L: Launcher>(launcher: L) {
    let service = service(
        launcher,
        Limits {
            max_cpu: Some(Duration::from_secs(1)),
            background: true,
            ..Limits::default()
        },
    );
    let outcome = run_source(
        &service,
        "export async function main() { for (;;) {} }",
        20_000,
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Limit && error.message.contains("CPU")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

async fn a_full_heap_is_out_of_memory<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let outcome = run_source(
        &service,
        "export async function main() { const kept = []; for (;;) kept.push(new Array(100000).fill(Math.random())); }",
        30_000,
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Limit
            && error.message.contains("ran out of memory")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

async fn the_token_is_redacted<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let token = "fixture-secret-token";
    let (events, outcome, _) = execute(
        &service,
        request(
            "export function main({token}) { console.log(token); Deno.stderr.writeSync(new TextEncoder().encode(token + '\\n')); return {[token]: token}; }",
            10_000,
        ),
        RunEnvironment {
            token: token.into(),
            ..RunEnvironment::default()
        },
    )
    .await;
    let serialized = serde_json::to_string(&(events, &outcome)).expect("json");
    assert!(
        !serialized.contains(token),
        "the run credential escaped redaction"
    );
    service.shutdown().await;
}

async fn an_unattended_program_gets_its_arguments<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        unattended: Some(Unattended {
            arguments: serde_json::json!({"trigger": {"subject": "Invoice 7"}})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            dry_run: true,
        }),
        ..RunEnvironment::default()
    };
    let source = r#"
export async function main(context) {
  return { subject: context.trigger.subject, connect: typeof Deno.connect };
}
"#;
    let (_, outcome, _) = execute(&service, request(source, 10_000), environment).await;
    assert_eq!(
        succeeded(outcome),
        serde_json::json!({"subject": "Invoice 7", "connect": "undefined"})
    );
    service.shutdown().await;
}

async fn a_program_calls_its_module<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let module = "export async function add(a: number, b: number) { return {sum: a + b}; }";
    let source = r#"
export async function main({ module }) {
  return await module.add(2, 3);
}
"#;
    let (_, outcome, _) = execute(
        &service,
        ExecuteRequest {
            source: source.into(),
            timeout_ms: 20_000,
            module: Some(module.into()),
            approved_methods: None,
        },
        RunEnvironment::default(),
    )
    .await;
    assert_eq!(succeeded(outcome), serde_json::json!({"sum": 5}));
    service.shutdown().await;
}

async fn a_gated_run_is_audited<L: Launcher>(launcher: L) {
    let service = service(launcher, Limits::default());
    let (host, _seen) = recording_host().await;
    let source = r#"
export async function main({ macro }) {
  await macro.documents.byId("doc-1").rename("x");
  return "done";
}
"#;
    let (_, outcome, audit) = execute(
        &service,
        ExecuteRequest {
            source: source.into(),
            timeout_ms: 20_000,
            module: None,
            approved_methods: Some(["documents.byId".to_owned()].into_iter().collect()),
        },
        with_hosts(&[("storage", &host)]),
    )
    .await;
    let audit = audit.unwrap_or_else(|| panic!("a gated run has an audit: {outcome:?}"));
    assert!(audit.called.contains("documents.byId"), "{audit:?}");
    assert!(audit.unapproved.contains("Document.rename"), "{audit:?}");
    service.shutdown().await;
}

async fn checks_report_diagnostics<L: Launcher>(launcher: L) {
    let environment = DenoEnvironment::new(launcher, HEAP_MB).expect("environment");
    let check = |source: &str| CheckRequest {
        files: vec![SourceFile {
            name: "main.ts".into(),
            source: source.into(),
        }],
        declarations: String::new(),
        imports: SDK_AND_HANDLEBARS_IMPORTS
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    };
    let clean = environment
        .check(check(
            "export async function main(): Promise<number> { return 1; }",
        ))
        .await
        .expect("the check ran");
    assert!(clean.diagnostics.is_empty(), "{:?}", clean.diagnostics);
    let wrong = environment
        .check(check(
            "export async function main(): Promise<number> { return 'no'; }",
        ))
        .await
        .expect("the check ran");
    assert!(!wrong.diagnostics.is_empty());
    environment.shutdown().await;
}
