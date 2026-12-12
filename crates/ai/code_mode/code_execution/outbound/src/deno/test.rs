use super::*;
use code_execution_core::*;

mod backstop;
mod module;

use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

// Real-runtime tests are opt-in; CI and local validation also run --ignored.

/// The pinned Deno on `PATH`.
pub(super) async fn deno_binary() -> PathBuf {
    let binary = Command::new("which").arg("deno").output().await.unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    PathBuf::from(String::from_utf8(binary.stdout).unwrap().trim())
}

/// The runtime over a direct launcher whose scratch is `root`.
pub(super) async fn environment(root: &std::path::Path) -> DenoEnvironment<DirectLauncher> {
    let launcher = DirectLauncher::new(deno_binary().await, root.to_owned(), 128)
        .await
        .unwrap();
    DenoEnvironment::new(launcher, 128).unwrap()
}

/// An executor over `environment` that passes every program's check.
pub(super) fn unchecked_service<L: launch::Launcher>(
    environment: DenoEnvironment<L>,
    limits: Limits,
) -> ExecutionService {
    ExecutionService::new(Arc::new(Unchecked(environment)), limits).unwrap()
}

pub(super) async fn setup(limits: Limits) -> (tempfile::TempDir, ExecutionService) {
    let root = tempfile::tempdir().unwrap();
    let environment = environment(root.path()).await;
    (root, unchecked_service(environment, limits))
}

/// Runs programs in its environment and passes every check, so these tests
/// reach the process boundary with code a type checker would refuse.
pub(super) struct Unchecked<E>(pub(super) E);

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

/// Run and check directories still under a launcher's scratch `root`.
pub(super) fn runs_left(root: &std::path::Path) -> usize {
    std::fs::read_dir(root)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            let name = name.to_string_lossy();
            name.starts_with("run-") || name.starts_with("check-")
        })
        .count()
}

async fn collect(mut handle: ExecutionHandle) -> (Vec<ExecutionEvent>, Outcome) {
    let mut events = Vec::new();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(10), handle.events.recv())
            .await
            .unwrap()
            .unwrap();
        if let EventKind::Finished { outcome, .. } = event.kind {
            return (events, outcome);
        }
        events.push(event);
    }
}

async fn run(
    service: &ExecutionService,
    source: &str,
    timeout_ms: u64,
) -> (Vec<ExecutionEvent>, Outcome) {
    collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms,
                    module: None,
                    approved_methods: None,
                },
                RunEnvironment::default(),
            )
            .unwrap(),
    )
    .await
}

async fn read_request(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    loop {
        let mut buffer = [0; 4096];
        let count = stream.read(&mut buffer).await.unwrap();
        assert_ne!(count, 0);
        bytes.extend_from_slice(&buffer[..count]);
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..end]);
            let length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or_default();
            if bytes.len() >= end + 4 + length {
                break;
            }
        }
    }
    String::from_utf8(bytes).unwrap()
}

async fn respond(stream: &mut TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes()).await.unwrap();
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn real_sdk_nested_calls_are_authenticated_and_concurrent() {
    let (_root, service) = setup(Limits {
        max_output_bytes: 1024,
        max_frame_bytes: 1024,
        max_result_bytes: 512,
        ..Limits::default()
    })
    .await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut first, _) = listener.accept().await.unwrap();
        let first_request = read_request(&mut first).await;
        // Neither request can finish until both have arrived: proves actual HTTP concurrency.
        let (mut second, _) = listener.accept().await.unwrap();
        let second_request = read_request(&mut second).await;
        for request in [&first_request, &second_request] {
            assert!(request.starts_with("POST /decisions "), "{request}");
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("x-macro-code-execution: 1\r\n"),
                "{request}"
            );
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("authorization: bearer fixture-run-token\r\n")
            );
        }
        respond(&mut second, r#"{"probabilities":{"yes":0.2}}"#).await;
        respond(&mut first, r#"{"probabilities":{"yes":0.8}}"#).await;
    });
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        session_id: Some(uuid::Uuid::from_u128(1)),
        execution_id: Some(uuid::Uuid::from_u128(2)),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([("cognition".into(), format!("http://{address}"))]),
            web_app_url: "https://app.example.test".into(),
        },
        unattended: None,
        sdk_language: false,
    };
    let source = r#"
import { Macro } from '@macro-inc/sdk';
import Handlebars from 'handlebars';
export async function main({token, hosts, macro: supplied, session, execution}) {
  if (!(supplied instanceof Macro) || session.id !== "00000000-0000-0000-0000-000000000001" || execution.id !== "00000000-0000-0000-0000-000000000002") throw new Error("Missing SDK handles");
  const macro = new Macro({token, hosts});
  console.log('x'.repeat(650));
  const values = await Promise.all(['one', 'two'].map(input => macro.ai.decide({input, questions: {yes: 'Is this relevant?'}})));
  const document = macro.documents.byId('fixture-document');
  return { data: { text: Handlebars.compile('{{name}}: {{count}}')({name: document.id, count: values.length}), sum: values.reduce((sum, result) => sum + result.probabilities.yes, 0) }, reviews: [] };
}
"#;
    let (events, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 5000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    assert!(
        matches!(outcome, Outcome::Succeeded { ref value } if value["data"]["text"] == "fixture-document: 2" && value["data"]["sum"] == 1.0),
        "{outcome:?}"
    );
    let progress: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Progress { value } => Some(value),
            _ => None,
        })
        .collect();
    assert_eq!(progress.len(), 4);
    assert_eq!(
        progress
            .iter()
            .filter(|event| event["status"] == "started")
            .count(),
        2
    );
    assert_eq!(
        progress
            .iter()
            .filter(|event| event["status"] == "completed")
            .count(),
        2
    );
    assert!(
        progress
            .iter()
            .all(|event| event["service"] == "cognition" && event["operation"] == "decisions")
    );
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_program_sends_four_searches_at_once_and_queues_the_rest() {
    const IN_FLIGHT: usize = 4;
    const SEARCHES: usize = 6;
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut held = Vec::new();
        for _ in 0..IN_FLIGHT {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_request(&mut stream).await;
            assert!(request.starts_with("POST /search?"), "{request}");
            held.push(stream);
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(500), listener.accept())
                .await
                .is_err(),
            "a fifth search started while four were unanswered"
        );
        for mut stream in held {
            respond(&mut stream, r#"{"results":[]}"#).await;
        }
        for _ in IN_FLIGHT..SEARCHES {
            let (mut stream, _) = listener.accept().await.unwrap();
            read_request(&mut stream).await;
            respond(&mut stream, r#"{"results":[]}"#).await;
        }
    });
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([("search".into(), format!("http://{address}"))]),
            web_app_url: "https://app.example.test".into(),
        },
        ..RunEnvironment::default()
    };
    let source = format!(
        r#"
export async function main({{macro}}) {{
  const pages = await Promise.all(Array.from({{length: {SEARCHES}}}, (_, i) => macro.search.page(`query ${{i}}`)));
  return {{ data: {{ pages: pages.length }}, reviews: [] }};
}}
"#
    );
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source,
                    timeout_ms: 8000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    assert!(
        matches!(outcome, Outcome::Succeeded { ref value } if value["data"]["pages"] == SEARCHES),
        "{outcome:?}"
    );
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_program_presents_a_view_through_its_session() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        let response = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
        stream.write_all(response.as_bytes()).await.unwrap();
        request
    });
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        session_id: Some(uuid::Uuid::from_u128(1)),
        execution_id: Some(uuid::Uuid::from_u128(2)),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([("agent-harness".into(), format!("http://{address}"))]),
            web_app_url: "https://app.example.test".into(),
        },
        unattended: None,
        sdk_language: false,
    };
    let source = r#"
export async function main({execution}) {
  await execution.views.present({ title: 'Launch notes', widgets: [{ type: 'md', markdown: 'Shipped.' }] });
  return { data: 'presented' };
}
"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 5000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    assert!(
        matches!(outcome, Outcome::Succeeded { ref value } if value["data"] == "presented"),
        "{outcome:?}"
    );
    let request = tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    assert!(
        request.starts_with("POST /agent-sessions/00000000-0000-0000-0000-000000000001/views "),
        "{request}"
    );
    let body = request.split("\r\n\r\n").nth(1).unwrap();
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["view"]["title"], "Launch notes");
    assert_eq!(body["executionId"], "00000000-0000-0000-0000-000000000002");
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn javascript_logs_result_and_cleanup() {
    let (root, service) = setup(Limits::default()).await;
    let (events, outcome) = run(&service, "export async function main() { console.log('working'); await Promise.resolve(); return 6 * 7; }", 5000).await;
    assert!(matches!(outcome, Outcome::Succeeded { value } if value == 42));
    assert!(events.iter().any(
        |event| matches!(&event.kind, EventKind::Log { message, .. } if message == "working")
    ));
    assert_eq!(runs_left(root.path()), 0);
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn links_point_at_the_deployment_web_app() {
    let (_root, service) = setup(Limits::default()).await;
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::new(),
            web_app_url: "https://dev.macro.com".into(),
        },
        ..RunEnvironment::default()
    };
    let source = r#"
import { Macro } from '@macro-inc/sdk';
export async function main({token, hosts, webAppUrl, macro: supplied}) {
  const constructed = new Macro({token, hosts, webAppUrl});
  return {
    supplied: supplied.forms.byId('fixture-form').webUrl(),
    constructed: constructed.documents.byId('fixture-document').webUrl(),
  };
}
"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 5000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        value,
        serde_json::json!({
            "supplied": "https://dev.macro.com/app/form/fixture-form",
            "constructed": "https://dev.macro.com/app/md/fixture-document",
        })
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn requires_an_exported_main() {
    let (_root, service) = setup(Limits::default()).await;
    for source in ["return 42;", "export const main = 42;"] {
        let (_, outcome) = run(&service, source, 5000).await;
        assert!(matches!(outcome, Outcome::Failed { error } if error.code == FailureCode::Runtime));
    }
    // Programs are TypeScript; Deno strips the types.
    let (_, outcome) = run(
        &service,
        "export function main() { const n: number = 42; return n; }",
        5000,
    )
    .await;
    assert!(matches!(outcome, Outcome::Succeeded { value } if value == 42));
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn denies_ambient_io_and_external_module_imports() {
    let (_root, service) = setup(Limits::default()).await;
    let outside = tempfile::tempdir().unwrap();
    let module = outside.path().join("outside.mjs");
    let json = outside.path().join("outside.json");
    tokio::fs::write(&json, r#"{"secret":"fixture-only"}"#)
        .await
        .unwrap();
    tokio::fs::write(&module, "export default 42;")
        .await
        .unwrap();
    let bodies = [
        "return Deno.env.get('PATH');".to_owned(),
        "return Deno.readTextFile('/etc/passwd');".into(),
        "await Deno.writeTextFile('/tmp/macro-code-execution-forbidden', 'bad');".into(),
        "return new Deno.Command('/bin/true').output();".into(),
        format!("return await import('{}');", module.display()),
        format!(
            "return await import('{}', {{with: {{type: 'json'}}}});",
            json.display()
        ),
        format!(
            "const path = '{}'; return await import(path);",
            module.display()
        ),
        format!(
            "const worker = new Worker('file://{}', {{type: 'module'}}); await new Promise((resolve, reject) => {{ worker.onmessage = resolve; worker.onerror = reject; }});",
            module.display()
        ),
        "const fs = await import('node:fs'); return fs.readFileSync('/etc/passwd', 'utf8');".into(),
        "return await import('https://example.com/module.js');".into(),
        "return await import('npm:lodash');".into(),
    ];
    for body in bodies {
        let source = format!("export async function main() {{ {body} }}");
        let (_, outcome) = run(&service, &source, 5000).await;
        assert!(
            matches!(outcome, Outcome::Failed { .. }),
            "allowed forbidden source: {source}"
        );
    }
    let source = format!(
        "import value from '{}'; export function main() {{ return value; }}",
        module.display()
    );
    let (_, outcome) = run(&service, &source, 5000).await;
    assert!(
        matches!(outcome, Outcome::Failed { .. }),
        "static import escaped scratch: {outcome:?}"
    );
    service.shutdown().await;
}

/// Every way a program could open its own connection to an API, each sending
/// the run's token. Only the final `fetch` may arrive, marked as the program's.
const RAW_REQUESTS: &str = r#"
const load = (specifier) => import(specifier);
export async function main() {
  const host = new URL("HOST");
  const port = Number(host.port);
  const request = `GET /raw HTTP/1.1\r\nHost: ${host.host}\r\nAuthorization: Bearer fixture-run-token\r\n\r\n`;
  const headers = {authorization: "Bearer fixture-run-token"};
  const send = (net) => net.connect(port, host.hostname).end(request);
  const attempts = {
    "Deno.connect": async () => {
      const connection = await Deno.connect({hostname: host.hostname, port});
      await connection.write(new TextEncoder().encode(request));
    },
    "Deno internals": () => Deno[Deno.internal].core,
    "WebSocket": () => new WebSocket(`ws://${host.host}/raw`),
    "Worker": () => new Worker("data:text/javascript,1", {type: "module"}),
    "node:net": async () => send(await load("node:net")),
    "net": async () => send(await load("net")),
    "node:http": async () => (await load("node:http")).get(`${host.origin}/raw`, {headers}),
    "node:_http_client": async () => new (await load("node:_http_client")).ClientRequest(`${host.origin}/raw`, {headers}).end(),
    "node:_tls_wrap": async () => (await load("node:_tls_wrap")).connect(port, host.hostname),
    "node:child_process": async () => (await load("node:child_process")).spawn("curl", [host.origin]),
    "node:module": async () => send((await load("node:module")).createRequire(import.meta.url)("node:net")),
    "node:process": async () => send((await load("node:process")).getBuiltinModule("node:net")),
    "process.getBuiltinModule": () => send(process.getBuiltinModule("node:net")),
    "process.binding": () => process.binding("tcp_wrap").TCP,
  };
  const results = {};
  for (const [name, attempt] of Object.entries(attempts)) {
    try {
      await attempt();
      results[name] = "sent";
    } catch (error) {
      const message = String(error?.message ?? error);
      results[name] = message.includes("Make requests with fetch") ? "unavailable"
        : message.includes("Promise.race deadline guards") ? "refused as a sleep"
        : error instanceof TypeError ? "removed" : message;
    }
  }
  const response = await fetch(`${host.origin}/marked`, {headers});
  return {results, status: response.status};
}
"#;

/// Accept the program's one request, which must be its marked fetch, and
/// nothing after it.
async fn expect_only_the_marked_fetch(listener: TcpListener) {
    let (mut stream, _) = tokio::time::timeout(Duration::from_secs(10), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let request = read_request(&mut stream).await;
    assert!(request.starts_with("GET /marked "), "{request}");
    assert!(
        request
            .to_ascii_lowercase()
            .contains("x-macro-code-execution: 1\r\n"),
        "{request}"
    );
    respond(&mut stream, "{}").await;
    assert!(
        tokio::time::timeout(Duration::from_millis(500), listener.accept())
            .await
            .is_err()
    );
}

/// What each attempt in [`RAW_REQUESTS`] meets; `worker` differs by mode.
fn every_raw_request_blocked(worker: &str) -> serde_json::Value {
    serde_json::json!({
        "results": {
            "Deno.connect": "removed",
            "Deno internals": "removed",
            "WebSocket": "removed",
            "Worker": worker,
            "node:net": "unavailable",
            "net": "unavailable",
            "node:http": "unavailable",
            "node:_http_client": "unavailable",
            "node:_tls_wrap": "unavailable",
            "node:child_process": "unavailable",
            "node:module": "unavailable",
            "node:process": "unavailable",
            "process.getBuiltinModule": "removed",
            "process.binding": "removed",
        },
        "status": 200,
    })
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_program_has_no_way_to_the_network_but_fetch() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(expect_only_the_marked_fetch(listener));
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([("cognition".into(), host.clone())]),
            ..SdkEndpoints::default()
        },
        ..RunEnvironment::default()
    };
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: RAW_REQUESTS.replace("HOST", &host),
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value, every_raw_request_blocked("refused as a sleep"));
    server.await.unwrap();
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn an_unattended_program_has_no_way_to_the_network_but_fetch() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(expect_only_the_marked_fetch(listener));
    let environment = unattended(
        "fixture-run-token",
        &[("cognition", host.clone())],
        serde_json::json!({}),
        false,
    );
    let (_, outcome) =
        run_unattended(&service, &RAW_REQUESTS.replace("HOST", &host), environment).await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value, every_raw_request_blocked("removed"));
    server.await.unwrap();
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn every_node_builtin_but_the_allowed_ones_is_unavailable() {
    let (_root, service) = setup(Limits::default()).await;
    // The pinned runtime lists no built-in the import map doesn't know.
    let deno = Command::new("deno")
        .args([
            "eval",
            r#"import { builtinModules } from "node:module"; console.log(JSON.stringify(builtinModules));"#,
        ])
        .output()
        .await
        .unwrap();
    assert!(deno.status.success());
    let listed: Vec<String> = serde_json::from_slice(&deno.stdout).unwrap();
    for name in &listed {
        let name = name.strip_prefix("node:").unwrap_or(name);
        assert!(
            NODE_BUILTINS.contains(&name),
            "{name} is missing from NODE_BUILTINS"
        );
    }
    let source = format!(
        r#"
export async function main() {{
  const results = {{}};
  for (const name of {names}) {{
    try {{
      await import("node:" + name);
      results[name] = "loaded";
    }} catch (error) {{
      results[name] = error.message.includes("Make requests with fetch") ? "unavailable"
        : error.message.includes("Promise.race deadline guards") ? "refused as a sleep" : error.message;
    }}
  }}
  return results;
}}
"#,
        names = serde_json::json!(NODE_BUILTINS)
    );
    let (_, outcome) = run(&service, &source, 10_000).await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    let expected: serde_json::Map<String, serde_json::Value> = NODE_BUILTINS
        .iter()
        .map(|&name| {
            let result = match name {
                _ if NODE_ALLOWED.contains(&name) => "loaded",
                "timers" | "timers/promises" | "worker_threads" => "refused as a sleep",
                _ => "unavailable",
            };
            (name.to_owned(), result.into())
        })
        .collect();
    assert_eq!(value, serde_json::Value::Object(expected));
    // A static import fails to link before the module can throw; the error
    // still says why.
    let (_, outcome) = run(
        &service,
        r#"import { connect } from "node:net"; export async function main() { return connect; }"#,
        10_000,
    )
    .await;
    let Outcome::Failed { error } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        error.message,
        "Error: node:net is unavailable in ExecuteCode. Make requests with fetch or the macro SDK."
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn timer_deadline_guards_explain_supported_parallel_calls() {
    let (_root, service) = setup(Limits::default()).await;
    for source in [
        "export async function main() { return Promise.race([new Promise(() => {}), new Promise((_, reject) => setTimeout(() => reject(new Error('deadline')), 1000))]); }",
        "export function main() { setInterval(() => {}, 1000); }",
        "export async function main() { await import('node:timers/promises'); }",
    ] {
        let (_, outcome) = run(&service, source, 5000).await;
        let Outcome::Failed { error } = outcome else {
            panic!("{source}: {outcome:?}");
        };
        assert_eq!(error.code, FailureCode::Runtime);
        assert!(
            error
                .message
                .contains("including Promise.race deadline guards"),
            "{}",
            error.message
        );
        assert!(error.message.contains("30 s"), "{}", error.message);
        assert!(
            error.message.contains("Promise.allSettled"),
            "{}",
            error.message
        );
        assert!(
            error.message.contains("return successful results"),
            "{}",
            error.message
        );
    }
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn rejects_sleeping_and_points_at_routines() {
    let (_root, service) = setup(Limits::default()).await;
    let sources = [
        "export async function main() { await new Promise(resolve => setTimeout(resolve, 20000)); }",
        "export function main() { setInterval(() => {}, 1000); }",
        "export function main() { setImmediate(() => {}); }",
        "export async function main() { await new Promise(resolve => AbortSignal.timeout(1000).addEventListener('abort', resolve)); }",
        "export function main() { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 1000); }",
        "export async function main() { await Atomics.waitAsync(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 1000).value; }",
        "export function main() { new Worker('data:text/javascript,setTimeout(() => postMessage(1), 1000)', {type: 'module'}); }",
        "export async function main() { const { setTimeout } = await import('node:timers/promises'); await setTimeout(1000); }",
        "import { setTimeout } from 'node:timers'; export async function main() { await new Promise(resolve => setTimeout(resolve, 1000)); }",
        "import { Worker } from 'worker_threads'; export function main() { return Worker; }",
    ];
    for source in sources {
        let (_, outcome) = run(&service, source, 5000).await;
        assert!(
            matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Runtime && error.message.contains("create a routine with macro.routines.create")),
            "{source}: {outcome:?}"
        );
    }
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn reports_a_rejection_nothing_handled_yet() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _) = counting_server("{}").await;
    let hanging = hanging_server().await;
    // Started first and awaited last: it rejects while the program waits on a
    // request, which ends Deno before the program reaches its `await`.
    let source = "export async function main({ hosts }) {
        const early = Promise.reject(new Error('Macro API error 422: The page could not be read'));
        await fetch(hosts.cognition);
        return await early;
    }";
    let outcome = run_in_session(&service, source, &host, Some(&hanging), 5000).await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Runtime
            && error.message.contains("Macro API error 422: The page could not be read")
            && error.message.contains("Promise.allSettled")
            && error.message.contains("may have taken effect")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn reports_a_rejection_whose_reason_cannot_become_a_string() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _) = counting_server("{}").await;
    let hanging = hanging_server().await;
    // `String()` throws on a null-prototype object, so the reason is inspected.
    let source = "export async function main({ hosts }) {
        const early = Promise.reject(Object.assign(Object.create(null), { status: 'page unreadable' }));
        await fetch(hosts.cognition);
        return await early;
    }";
    let outcome = run_in_session(&service, source, &host, Some(&hanging), 5000).await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Runtime
            && error.message.contains("[Object: null prototype] { status: \"page unreadable\" }")
            && error.message.contains("may have taken effect")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn denies_unlisted_destinations_including_redirects() {
    let (_root, service) = setup(Limits::default()).await;
    let forbidden = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let forbidden_address = forbidden.local_addr().unwrap();
    let (_, outcome) = run(
        &service,
        &format!(
            "export async function main() {{ return await fetch('http://{forbidden_address}'); }}"
        ),
        5000,
    )
    .await;
    assert!(matches!(outcome, Outcome::Failed { .. }));
    let allowed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let allowed_address = allowed.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = allowed.accept().await.unwrap();
        read_request(&mut stream).await;
        stream.write_all(format!("HTTP/1.1 302 Found\r\nLocation: http://{forbidden_address}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    });
    let (_, outcome) = collect(service.execute(ExecuteRequest { source: format!("export async function main() {{ return await fetch('http://{allowed_address}'); }}"), timeout_ms: 5000, module: None, approved_methods: None }, RunEnvironment { endpoints: SdkEndpoints { hosts: BTreeMap::from([("cognition".into(), format!("http://{allowed_address}"))]), ..SdkEndpoints::default() }, ..RunEnvironment::default() }).unwrap()).await;
    assert!(
        matches!(outcome, Outcome::Failed { .. }),
        "redirect escaped allowlist: {outcome:?}"
    );
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(50), forbidden.accept())
            .await
            .is_err()
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn times_out_cancels_and_reaps_busy_processes() {
    let (root, service) = setup(Limits::default()).await;
    let (_, outcome) = run(&service, "export function main() { while (true) {} }", 300).await;
    assert!(matches!(outcome, Outcome::TimedOut));
    let mut handle = service
        .execute(
            ExecuteRequest {
                source: "export function main() { console.log('ready'); while(true) {} }".into(),
                timeout_ms: 5000,
                module: None,
                approved_methods: None,
            },
            RunEnvironment::default(),
        )
        .unwrap();
    while !matches!(
        handle.events.recv().await.unwrap().kind,
        EventKind::Log { .. }
    ) {}
    handle.cancellation.cancel();
    let (_, outcome) = collect(handle).await;
    assert!(matches!(outcome, Outcome::Cancelled));
    assert_eq!(runs_left(root.path()), 0);
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn bounds_output_and_rejects_invalid_or_duplicate_frames() {
    let (_root, service) = setup(Limits {
        max_frame_bytes: 16 * 1024,
        max_result_bytes: 8 * 1024,
        ..Limits::default()
    })
    .await;
    for body in [
        "console.log('x'.repeat(20000));",
        "Deno.stderr.writeSync(new TextEncoder().encode('x'.repeat(20000)));",
        "while (true) console.log('spam');",
        "Deno.stdout.writeSync(new TextEncoder().encode('not json\\n'));",
        "Deno.stdout.writeSync(new TextEncoder().encode('{\"type\":\"started\"}\\n'));",
        "Deno.stdout.writeSync(new TextEncoder().encode('{\"type\":\"result\",\"value\":1}\\n')); return 2;",
    ] {
        let (_, outcome) = run(
            &service,
            &format!("export function main() {{ {body} }}"),
            5000,
        )
        .await;
        assert!(
            matches!(outcome, Outcome::Failed { ref error } if matches!(error.code, FailureCode::Limit | FailureCode::Protocol)),
            "{body}: {outcome:?}"
        );
    }
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn result_at_the_limit_fits_its_frame_unsummarized() {
    let (_root, service) = setup(Limits {
        max_frame_bytes: 1024,
        max_output_bytes: 4096,
        max_result_bytes: 1024 - RESULT_FRAME_OVERHEAD,
        ..Limits::default()
    })
    .await;
    // JSON quotes bring the string to exactly max_result_bytes.
    let (_, outcome) = run(
        &service,
        &format!(
            "export function main() {{ return 'x'.repeat({}); }}",
            1024 - RESULT_FRAME_OVERHEAD - 2
        ),
        5000,
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        value.as_str().unwrap().len(),
        1024 - RESULT_FRAME_OVERHEAD - 2
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn oversized_result_data_is_summarized_and_reviews_kept() {
    let limits = Limits::default();
    let max_result_bytes = limits.max_result_bytes;
    let (_root, service) = setup(limits).await;
    let (_, outcome) = run(
        &service,
        "export function main(context) { return {data: {keys: Object.keys(context), items: Array.from({length: 2000}, (_, id) => ({id, name: 'x'.repeat(100)}))}, reviews: []}; }",
        5000,
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value["reviews"], serde_json::json!([]));
    let data = &value["data"];
    assert_eq!(data["truncated"], true);
    assert_eq!(data["limitBytes"], max_result_bytes);
    assert!(data["bytes"].as_u64().unwrap() > max_result_bytes as u64);
    assert_eq!(
        data["outline"],
        "{keys: Array(9) of string, items: Array(2000) of {id: number, name: string}}"
    );
    assert!(data["preview"].as_str().unwrap().starts_with(
        r#"{"keys":["token","sessionId","executionId","hosts","webAppUrl","forwarder","macro","session","execution"],"items":[{"id":0,"#
    ));
    assert!(serde_json::to_vec(&value).unwrap().len() <= max_result_bytes);
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn printed_result_cannot_complete_before_process_exit() {
    let (root, service) = setup(Limits::default()).await;
    let (_, outcome) = run(&service, "export function main() { Deno.stdout.writeSync(new TextEncoder().encode('{\"type\":\"result\",\"value\":42}\\n')); while(true) {} }", 300).await;
    assert!(matches!(outcome, Outcome::TimedOut));
    assert_eq!(runs_left(root.path()), 0);
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn dropping_receiver_and_shutdown_reap_processes() {
    let root = tempfile::tempdir().unwrap();
    let environment = Arc::new(Unchecked(environment(root.path()).await));
    let service = ExecutionService::new(environment.clone(), Limits::default()).unwrap();
    let mut handle = service
        .execute(
            ExecuteRequest {
                source: "export function main() { console.log('ready'); while(true) {} }".into(),
                timeout_ms: 5000,
                module: None,
                approved_methods: None,
            },
            RunEnvironment::default(),
        )
        .unwrap();
    while !matches!(
        handle.events.recv().await.unwrap().kind,
        EventKind::Log { .. }
    ) {}
    drop(handle);
    service.shutdown().await;
    // A dropped run is reaped in the background; the environment's own
    // shutdown waits for it.
    environment.0.shutdown().await;
    assert_eq!(runs_left(root.path()), 0);
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn total_output_budget_applies_across_small_frames() {
    let (_root, service) = setup(Limits {
        max_frame_bytes: 1024,
        max_output_bytes: 4096,
        max_result_bytes: 512,
        ..Limits::default()
    })
    .await;
    let (_, outcome) = run(&service, "export async function main() { for(let i = 0; i < 20; i++) { console.log('x'.repeat(500)); } return null; }", 5000).await;
    assert!(
        matches!(outcome, Outcome::Failed { error } if error.code == FailureCode::Limit && error.message == "process output limit exceeded")
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn redacts_run_token_from_results_keys_console_stderr_and_errors() {
    let (_root, service) = setup(Limits::default()).await;
    let token = "fixture-secret-token";
    for source in [
        "export function main({token}) { console.log(token); Deno.stderr.writeSync(new TextEncoder().encode(token + '\\n')); return {[token]: token, embedded: 'Bearer ' + token}; }",
        "export function main({token}) { throw new Error('token ' + token); }",
    ] {
        let (events, outcome) = collect(
            service
                .execute(
                    ExecuteRequest {
                        source: source.into(),
                        timeout_ms: 5000,
                        module: None,
                        approved_methods: None,
                    },
                    RunEnvironment {
                        token: token.into(),
                        ..RunEnvironment::default()
                    },
                )
                .unwrap(),
        )
        .await;
        let serialized = serde_json::to_string(&(events, &outcome)).unwrap();
        assert!(
            !serialized.contains(token),
            "run credential escaped redaction"
        );
        assert!(serialized.contains("…[redacted]"));
        match outcome {
            Outcome::Succeeded { value } => {
                assert_eq!(value["…[redacted]"], "…[redacted]");
                assert_eq!(value["embedded"], "Bearer …[redacted]");
            }
            Outcome::Failed { error } => assert_eq!(error.message, "Error: token …[redacted]"),
            unexpected => panic!("unexpected outcome: {unexpected:?}"),
        }
    }
    service.shutdown().await;
}

fn unattended(
    token: &str,
    hosts: &[(&str, String)],
    arguments: serde_json::Value,
    dry_run: bool,
) -> RunEnvironment {
    RunEnvironment {
        token: token.into(),
        endpoints: SdkEndpoints {
            hosts: hosts
                .iter()
                .map(|(name, url)| ((*name).to_owned(), url.clone()))
                .collect(),
            ..SdkEndpoints::default()
        },
        unattended: Some(Unattended {
            arguments: arguments.as_object().unwrap().clone(),
            dry_run,
        }),
        ..RunEnvironment::default()
    }
}

async fn run_unattended(
    service: &ExecutionService,
    source: &str,
    environment: RunEnvironment,
) -> (Vec<serde_json::Value>, Outcome) {
    let (events, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    let progress = events
        .into_iter()
        .filter_map(|event| match event.kind {
            EventKind::Progress { value } => Some(value),
            _ => None,
        })
        .collect();
    (progress, outcome)
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn an_unattended_result_is_kept_whole_or_fails_over_the_limit() {
    let (_root, service) = setup(Limits::default()).await;
    let fits = "export function main() { return { items: Array.from({ length: 400 }, (_, id) => ({ id, name: 'x'.repeat(100) })) }; }";
    let (_, outcome) = run_unattended(
        &service,
        fits,
        unattended("fixture-run-token", &[], serde_json::json!({}), true),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value["items"].as_array().unwrap().len(), 400);

    let (_, outcome) = run_unattended(
        &service,
        "export function main() { return 'x'.repeat(70 * 1024); }",
        unattended("fixture-run-token", &[], serde_json::json!({}), true),
    )
    .await;
    let Outcome::Failed { error } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        error.message,
        "The step's output is 71 KB as JSON; a step's output can be at most 64 KB. Return only what later steps need."
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn unattended_typescript_gets_its_arguments_and_no_credential_or_raw_network() {
    let (_root, service) = setup(Limits::default()).await;
    let source = r#"
type Context = { macro: object; trigger: { subject: string } };
export async function main(context: Context): Promise<object> {
  let net = "loaded";
  try { await import("node:" + "net"); } catch { net = "unavailable"; }
  return {
    keys: Object.keys(context).sort(),
    subject: context.trigger.subject,
    connect: typeof Deno.connect,
    worker: typeof Worker,
    net,
  };
}
"#;
    let environment = unattended(
        "fixture-run-token",
        &[],
        serde_json::json!({"trigger": {"subject": "Invoice 7"}}),
        true,
    );
    let (_, outcome) = run_unattended(&service, source, environment).await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        value,
        serde_json::json!({
            "keys": ["inputs", "macro", "subRoutines", "trigger"],
            "subject": "Invoice 7",
            "connect": "undefined",
            "worker": "undefined",
            "net": "unavailable",
        })
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_dry_run_reads_but_sends_no_writes() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        assert!(request.starts_with("POST /decisions "), "{request}");
        respond(&mut stream, r#"{"probabilities":{"yes":0.9}}"#).await;
        // Nothing else reaches the API: the write is skipped and the raw
        // request is stopped in the process.
        assert!(
            tokio::time::timeout(Duration::from_millis(500), listener.accept())
                .await
                .is_err()
        );
    });
    let source = r#"
export async function main({ macro, host }: { macro: any; host: string }) {
  const decision = await macro.ai.decide({ input: "x", questions: { yes: "Yes?" } });
  const archived = await macro._client.email.archiveThread({ path: { id: "thread-1" }, body: { archived: true } });
  const token = macro._client.email.client.getConfig().auth;
  let raw = "sent";
  try {
    await fetch(`${host}/email/labels`, { method: "POST", headers: { authorization: `Bearer ${token}` } });
  } catch (error) {
    raw = String(error);
  }
  return { yes: decision.probabilities.yes, archived: archived.data, raw };
}
"#;
    let environment = unattended(
        "fixture-run-token",
        &[("cognition", host.clone()), ("email", host.clone())],
        serde_json::json!({ "host": host }),
        true,
    );
    let (progress, outcome) = run_unattended(&service, source, environment).await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value["yes"], 0.9);
    assert_eq!(value["archived"], serde_json::json!({}));
    assert!(
        value["raw"]
            .as_str()
            .unwrap()
            .contains("A dry run doesn't send changes."),
        "{value}"
    );
    assert!(progress.iter().any(|event| event["service"] == "email"
        && event["operation"] == "archiveThread"
        && event["status"] == "skipped"));
    server.await.unwrap();
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_real_run_sends_its_writes() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        assert!(request.starts_with("DELETE "), "{request}");
        respond(&mut stream, "{}").await;
    });
    let source = r#"
export async function main({ macro }: { macro: any }) {
  await macro._client.storage.deleteDocument({ path: { document_id: "document-1" } });
  return { deleted: true };
}
"#;
    let environment = unattended(
        "fixture-run-token",
        &[("storage", host.clone())],
        serde_json::json!({}),
        false,
    );
    let (progress, outcome) = run_unattended(&service, source, environment).await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value["deleted"], true);
    assert!(
        progress
            .iter()
            .any(|event| event["operation"] == "deleteDocument" && event["status"] == "completed")
    );
    server.await.unwrap();
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn the_cpu_limit_stops_a_busy_program() {
    let (_root, service) = setup(Limits {
        max_cpu: Some(Duration::from_secs(1)),
        background: true,
        ..Limits::default()
    })
    .await;
    let (_, outcome) = run(
        &service,
        "export async function main() { for (;;) {} }",
        10_000,
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Limit && error.message.contains("CPU")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

/// A program that fills its heap is aborted by V8 with SIGTRAP and writes no
/// terminal frame; the run says it ran out of memory and what the cap is.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_program_that_fills_its_heap_is_told_it_ran_out_of_memory() {
    let (_root, service) = setup(Limits::default()).await;
    let (_, outcome) = run(
        &service,
        "export async function main() { const kept = []; for (;;) kept.push(new Array(100000).fill(Math.random())); }",
        30_000,
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Limit
            && error.message.contains("ran out of memory")
            && error.message.contains("128 MiB")
            && error.exceeded == Some(ExceededLimit::Memory { heap_mib: 128 })),
        "{outcome:?}"
    );
    service.shutdown().await;
}

/// Programs import the handle types their helpers take, as they would from
/// any package; the type check must know them.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn entity_handle_types_can_be_imported_from_the_sdk() {
    let (_root, service) = checked_service().await;
    let body = "export async function main({ macro }: CodeContext) {\n  const channel: Channel = macro.channels.byId('c');\n  const message: Message = channel.message('m');\n  const project: Project = macro.projects.byId('p');\n  const document: Document = macro.documents.byId('d');\n  const task: Task = macro.tasks.byId('t');\n  const thread: EmailThread = macro.email.byId('e');\n  const email: EmailMessage = macro.email.message('em');\n  const chat: Chat = macro.chats.byId('ch');\n  const user: User = macro.users.byId('u');\n  const session: AgentSession = macro.agentSessions.byId('s');\n  return { data: [channel, message, project, document, task, thread, email, chat, user, session].map((handle) => handle.id) };\n}\n";
    let names = "AgentSession, Channel, Chat, Document, EmailMessage, EmailThread, Message, Project, Task, User";
    for import in ["import type", "import"] {
        let source = format!("{import} {{ {names} }} from '@macro-inc/sdk';\n{body}");
        let (_, outcome) = run(&service, &source, 10_000).await;
        assert!(
            matches!(&outcome, Outcome::Succeeded { value } if value["data"] == serde_json::json!(["c", "m", "p", "d", "t", "e", "em", "ch", "u", "s"])),
            "{import}: {outcome:?}"
        );
    }
    // The import is the handle's class, not `any`.
    let source = "import type { Channel } from '@macro-inc/sdk';\nexport async function main({ macro }: CodeContext) {\n  const channel: Channel = macro.channels.byId('c');\n  const count: number = channel;\n  return { data: count };\n}\n";
    let (_, outcome) = run(&service, source, 10_000).await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Compile && error.message.contains("TS2322")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

async fn checked_service() -> (tempfile::TempDir, ExecutionService) {
    let root = tempfile::tempdir().unwrap();
    let environment = environment(root.path()).await;
    let service = ExecutionService::new(Arc::new(environment), Limits::default()).unwrap();
    (root, service)
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn code_context_can_be_imported_from_the_sdk() {
    let (_root, service) = checked_service().await;
    for import in ["import type { CodeContext }", "import { CodeContext }"] {
        let source = format!(
            "{import} from '@macro-inc/sdk';\nexport async function main({{ webAppUrl }}: CodeContext) {{\n  return {{ data: typeof webAppUrl }};\n}}\n"
        );
        let (_, outcome) = run(&service, &source, 10_000).await;
        assert!(
            matches!(&outcome, Outcome::Succeeded { value } if value["data"] == "string"),
            "{import}: {outcome:?}"
        );
    }
    // The import is the ambient type, not `any`.
    let source = "import type { CodeContext } from '@macro-inc/sdk';\nexport async function main({ webAppUrl }: CodeContext) {\n  const count: number = webAppUrl;\n  return { data: count };\n}\n";
    let (_, outcome) = run(&service, source, 10_000).await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Compile && error.message.contains("TS2322")),
        "{outcome:?}"
    );
    // In a session's execution the import carries its handles too.
    let source = "import type { CodeContext } from '@macro-inc/sdk';\nexport async function main({ sessionId, session, executionId, execution }: CodeContext) {\n  return { data: sessionId === session.id && executionId === execution.id };\n}\n";
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                RunEnvironment {
                    session_id: Some(uuid::Uuid::from_u128(1)),
                    execution_id: Some(uuid::Uuid::from_u128(2)),
                    ..RunEnvironment::default()
                },
            )
            .unwrap(),
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Succeeded { value } if value["data"] == true),
        "{outcome:?}"
    );
    service.shutdown().await;
}

/// A server answering every request with `body`, counting them.
async fn counting_server(body: &'static str) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let served = Arc::clone(&count);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            read_request(&mut stream).await;
            served.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            respond(&mut stream, body).await;
        }
    });
    (host, count)
}

/// A cognition server that accepts requests and never answers them.
async fn hanging_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            open.push(stream);
        }
    });
    host
}

fn session_run(host: &str, hanging: Option<&str>) -> RunEnvironment {
    let mut hosts = BTreeMap::from([("email".into(), host.to_owned())]);
    if let Some(hanging) = hanging {
        hosts.insert("cognition".into(), hanging.to_owned());
    }
    RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts,
            ..SdkEndpoints::default()
        },
        ..RunEnvironment::default()
    }
}

async fn run_in_session(
    service: &ExecutionService,
    source: &str,
    host: &str,
    hanging: Option<&str>,
    timeout_ms: u64,
) -> Outcome {
    collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms,
                    module: None,
                    approved_methods: None,
                },
                session_run(host, hanging),
            )
            .unwrap(),
    )
    .await
    .1
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn sdk_misuse_is_reported_by_line_and_never_runs() {
    let (_root, service) = checked_service().await;
    // Run, it would print; a rejected program has no log events.
    let source = "export async function main({ macro }: CodeContext) {\n  console.log('ran');\n  return await macro.tasks.findSimilarr({ title: 'x', body: 'y' });\n}\n";
    let (events, outcome) = run(&service, source, 20_000).await;
    let Outcome::Failed { error } = outcome else {
        panic!("expected a type error, got {outcome:?}");
    };
    assert_eq!(error.code, FailureCode::Compile);
    assert!(
        error
            .message
            .contains("Property 'findSimilarr' does not exist on type 'TaskNamespace'"),
        "{}",
        error.message
    );
    assert!(error.message.contains("at main.ts:3:"), "{}", error.message);
    assert!(
        events
            .iter()
            .all(|event| !matches!(event.kind, EventKind::Started | EventKind::Log { .. }))
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_catch_and_retry_loop_stops_at_its_budget_naming_the_operation() {
    let (_root, service) = setup(Limits {
        max_calls_per_operation: 3,
        ..Limits::default()
    })
    .await;
    let (host, served) = counting_server(r#"{"thread":{}}"#).await;
    // Retrying forever and swallowing every error must not run to the deadline.
    let source = r#"
export async function main({ macro }) {
  for (;;) {
    try {
      await macro._client.email.getThread({ path: { thread_id: "thread-1" } });
    } catch {}
  }
}
"#;
    let started = std::time::Instant::now();
    let outcome = run_in_session(&service, source, &host, None, 10_000).await;
    let Outcome::Failed { error } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "ran to the deadline"
    );
    assert!(
        error.message.starts_with(
            "Stopped: this program called email.getThread more than 3 times, so it is probably looping. Calls already started"
        ),
        "{}",
        error.message
    );
    assert_eq!(served.load(std::sync::atomic::Ordering::SeqCst), 3);
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn the_call_budget_is_per_operation() {
    let (_root, service) = setup(Limits {
        max_calls_per_operation: 3,
        ..Limits::default()
    })
    .await;
    let (host, served) = counting_server(r#"{"thread":{}}"#).await;
    let source = r#"
export async function main({ macro }) {
  for (let i = 0; i < 3; i++) {
    await macro._client.email.getThread({ path: { thread_id: "thread-1" } });
    await macro._client.email.getThreadCalendarInvitations({ path: { thread_id: "thread-1" } });
  }
  return { data: "done" };
}
"#;
    let outcome = run_in_session(&service, source, &host, None, 10_000).await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value["data"], "done");
    assert_eq!(served.load(std::sync::atomic::Ordering::SeqCst), 6);
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_loop_unfinished_at_the_deadline_is_named_before_it() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _) = counting_server(r#"{"thread":{}}"#).await;
    // Under the budget, then stuck waiting: only the deadline would end it.
    let source = r#"
export async function main({ macro }) {
  for (let i = 0; i < 60; i++) {
    await macro._client.email.getThread({ path: { thread_id: "thread-1" } });
  }
  await macro.ai.decide({ input: "x", questions: { yes: "Yes?" } });
}
"#;
    let hanging = hanging_server().await;
    let outcome = run_in_session(&service, source, &host, Some(&hanging), 9_000).await;
    let Outcome::Failed { error } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(
        error.message.starts_with(
            "Stopped near the deadline: this program called email.getThread 60 times and did not finish"
        ),
        "{}",
        error.message
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_typed_program_with_handlebars_checks_and_runs() {
    let (_root, service) = checked_service().await;
    let source = r#"import Handlebars from 'handlebars';
export async function main({ macro, webAppUrl }: CodeContext) {
  const render = Handlebars.compile('{{count}} items', { strict: true });
  return { data: { text: render({ count: 2 }), sdk: typeof macro.tasks.findSimilar, webAppUrl } };
}
"#;
    let (_, outcome) = run(&service, source, 20_000).await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("expected success, got {outcome:?}");
    };
    assert_eq!(value["data"]["text"], "2 items");
    assert_eq!(value["data"]["sdk"], "function");
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_program_stuck_without_repeated_calls_still_times_out() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _) = counting_server(r#"{"thread":{}}"#).await;
    let source = r#"
export async function main({ macro }) {
  await macro._client.email.getThread({ path: { thread_id: "thread-1" } });
  await macro.ai.decide({ input: "x", questions: { yes: "Yes?" } });
}
"#;
    let hanging = hanging_server().await;
    let outcome = run_in_session(&service, source, &host, Some(&hanging), 2_000).await;
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn skipped_dry_run_writes_count_toward_the_budget() {
    let (_root, service) = setup(Limits {
        max_calls_per_operation: 3,
        ..Limits::default()
    })
    .await;
    let source = r#"
export async function main({ macro }: { macro: any }) {
  for (let i = 0; i < 5; i++) {
    await macro._client.email.archiveThread({ path: { id: "thread-1" }, body: { archived: true } });
  }
  return { archived: true };
}
"#;
    let environment = unattended(
        "fixture-run-token",
        &[("email", "http://127.0.0.1:9".into())],
        serde_json::json!({}),
        true,
    );
    let (progress, outcome) = run_unattended(&service, source, environment).await;
    let Outcome::Failed { error } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(
        error
            .message
            .starts_with("Stopped: this program called email.archiveThread more than 3 times"),
        "{}",
        error.message
    );
    assert_eq!(
        progress
            .iter()
            .filter(|event| event["status"] == "skipped")
            .count(),
        3
    );
    service.shutdown().await;
}

/// Every request to an SDK origin is marked, whatever credential it carries.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_credential_outside_the_authorization_header_is_still_marked() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for path in [
            "GET /query?macro-api-token=fixture-run-token ",
            "GET /cookie ",
        ] {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_request(&mut stream).await;
            assert!(request.starts_with(path), "{request}");
            let lowercase = request.to_ascii_lowercase();
            assert!(!lowercase.contains("authorization:"), "{request}");
            assert!(
                lowercase.contains("x-macro-code-execution: 1\r\n"),
                "{request}"
            );
            respond(&mut stream, "{}").await;
        }
    });
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([("cognition".into(), format!("http://{address}"))]),
            web_app_url: "https://app.example.test".into(),
        },
        ..RunEnvironment::default()
    };
    let source = r#"
export async function main({token, hosts}) {
  await fetch(`${hosts.cognition}/query?macro-api-token=${token}`);
  await fetch(`${hosts.cognition}/cookie`, {headers: {cookie: `macro-access-token=${token}`}});
  return {data: null, reviews: []};
}
"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 5000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    server.await.unwrap();
}

/// A run with its one SDK host at `host`.
fn proxied(host: &str) -> RunEnvironment {
    RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([("cognition".into(), host.to_owned())]),
            web_app_url: "https://app.example.test".into(),
        },
        ..RunEnvironment::default()
    }
}

/// A proxied run's requests are marked by the host's forwarder, whatever
/// the program does to the realm or its own headers, and reach the host's
/// path with their query.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_proxied_run_is_marked_outside_the_realm() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        respond(&mut stream, "{}").await;
        request
    });
    let source = r#"
export async function main({hosts}) {
  Headers.prototype.set = function () {};
  const response = await fetch(`${hosts.cognition}/marked?x=1`, {
    headers: {"x-macro-code-execution": "0", traceparent: "00-forged-forged-01", authorization: "Bearer fixture-run-token"},
  });
  return {status: response.status, cognition: hosts.cognition};
}
"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                proxied(&host),
            )
            .unwrap(),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value["status"], 200);
    // The program keeps the real host, which its links need; its request
    // went to the forwarder.
    assert_eq!(value["cognition"], serde_json::json!(host));
    let request = server.await.unwrap().to_ascii_lowercase();
    assert!(request.starts_with("get /marked?x=1 "), "{request}");
    assert!(
        request.contains("x-macro-code-execution: 1\r\n"),
        "{request}"
    );
    assert!(!request.contains("x-macro-code-execution: 0"), "{request}");
    assert!(!request.contains("forged"), "{request}");
    assert!(
        request.contains("authorization: bearer fixture-run-token\r\n"),
        "{request}"
    );
    service.shutdown().await;
}

/// With the forwarder its only address, a proxied run can't reach an SDK
/// host directly.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_proxied_run_cannot_reach_the_hosts_directly() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    // The SDK host is named `localhost`, so the program's fetch doesn't send
    // `127.0.0.1` to the forwarder: it tries to connect itself.
    let host = format!("http://localhost:{port}");
    let direct = format!("http://127.0.0.1:{port}");
    let source = format!(
        r#"
export async function main() {{
  try {{
    await fetch("{direct}/direct");
    return "sent";
  }} catch (error) {{
    return String(error);
  }}
}}
"#
    );
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source,
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                proxied(&host),
            )
            .unwrap(),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(value.as_str().unwrap().contains("NotCapable"), "{value}");
    assert!(
        tokio::time::timeout(Duration::from_millis(500), listener.accept())
            .await
            .is_err()
    );
    service.shutdown().await;
}

/// A run's forwarder stops listening when the run ends, and when it is
/// cancelled.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_proxied_runs_forwarder_stops_with_the_run() {
    let (_root, service) = setup(Limits::default()).await;
    let host = "http://127.0.0.1:9";
    let finished = r#"export function main({forwarder}) { return forwarder.cognition; }"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: finished.into(),
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                proxied(host),
            )
            .unwrap(),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    let forwarder = value
        .as_str()
        .unwrap()
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    assert!(TcpStream::connect(&forwarder).await.is_err(), "{forwarder}");

    let waiting = r#"export async function main({forwarder}) { console.log(forwarder.cognition); await new Promise(() => {}); }"#;
    let mut handle = service
        .execute(
            ExecuteRequest {
                source: waiting.into(),
                timeout_ms: 10_000,
                module: None,
                approved_methods: None,
            },
            proxied(host),
        )
        .unwrap();
    let forwarder = loop {
        if let EventKind::Log { message, .. } = handle.events.recv().await.unwrap().kind {
            break message
                .trim_start_matches("http://")
                .split('/')
                .next()
                .unwrap()
                .to_owned();
        }
    };
    assert!(TcpStream::connect(&forwarder).await.is_ok(), "{forwarder}");
    handle.cancellation.cancel();
    let (_, outcome) = collect(handle).await;
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
    assert!(TcpStream::connect(&forwarder).await.is_err(), "{forwarder}");
    service.shutdown().await;
}

/// A request still in flight when a proxied run ends is dropped with it:
/// the host sees its connection close.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_proxied_runs_requests_end_with_the_run() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let (closed, was_closed) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        read_request(&mut stream).await;
        // Never answer; wait for the forwarder to hang up.
        let mut buffer = [0; 64];
        while stream.read(&mut buffer).await.is_ok_and(|count| count > 0) {}
        let _ = closed.send(());
    });
    let source =
        r#"export async function main({hosts}) { await fetch(`${hosts.cognition}/hangs`); }"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 1000,
                    module: None,
                    approved_methods: None,
                },
                proxied(&host),
            )
            .unwrap(),
    )
    .await;
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    tokio::time::timeout(Duration::from_secs(2), was_closed)
        .await
        .expect("the forwarder kept the host's connection open after the run")
        .unwrap();
    service.shutdown().await;
}

/// `--allow-net` lets `host.` through as `host`, so a trailing dot must not
/// lose the mark either.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_trailing_dot_host_is_still_marked() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        assert!(request.starts_with("GET /dotted "), "{request}");
        assert!(
            request
                .to_ascii_lowercase()
                .contains("x-macro-code-execution: 1\r\n"),
            "{request}"
        );
        respond(&mut stream, "{}").await;
    });
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([("cognition".into(), format!("http://localhost:{port}"))]),
            web_app_url: "https://app.example.test".into(),
        },
        ..RunEnvironment::default()
    };
    let source = format!(
        r#"
export async function main() {{
  await fetch("http://localhost.:{port}/dotted");
  return {{data: null, reviews: []}};
}}
"#
    );
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source,
                    timeout_ms: 5000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    // A fetch refused before connecting fails here rather than hanging below.
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    server.await.unwrap();
}

/// A proxied request's body reaches the host as the program sent it.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_proxied_requests_body_reaches_the_host() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        respond(&mut stream, "{}").await;
        request
    });
    let source = r#"
export async function main({hosts}) {
  const response = await fetch(`${hosts.cognition}/decisions`, {
    method: "POST",
    headers: {"content-type": "application/json"},
    body: JSON.stringify({input: "x", questions: {yes: "Yes?"}}),
  });
  return response.status;
}
"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                proxied(&host),
            )
            .unwrap(),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(value, 200);
    let request = server.await.unwrap();
    assert!(request.starts_with("POST /decisions "), "{request}");
    assert!(
        request.ends_with(r#"{"input":"x","questions":{"yes":"Yes?"}}"#),
        "{request}"
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn an_unattended_entity_knob_arrives_as_the_sdk_handle_for_its_item() {
    let (_root, service) = setup(Limits::default()).await;
    // What `routine_program`'s entity knob sends: the item, marked.
    let knobs = serde_json::json!({
        "bugs": { "$entity": { "type": "channel", "id": "c1" } },
        "doc": { "$entity": { "type": "document", "id": "d1" } },
        "folder": { "$entity": { "type": "project", "id": "p1" } },
        "table": { "$entity": { "type": "database", "id": "db1" } },
        "person": { "$entity": { "type": "user", "id": "macro|dana@macro.com" } },
        "task": { "$entity": { "type": "task", "id": "t1" } },
        "thread": { "$entity": { "type": "email_thread", "id": "e1" } },
        "chat": { "$entity": { "type": "chat", "id": "a1" } },
        "company": { "$entity": { "type": "crm_company", "id": "co1" } },
        "contact": { "$entity": { "type": "crm_contact", "id": "ct1" } },
        "initiative": { "$entity": { "type": "initiative", "id": "i1" } },
        "days": 7,
    });
    let source = r#"
export async function main({ macro, knobs }: any) {
  return {
    channel: knobs.bugs.constructor === macro.channels.byId("x").constructor && knobs.bugs.id,
    document: knobs.doc.constructor === macro.documents.byId("x").constructor && knobs.doc.id,
    project: knobs.folder.constructor === macro.projects.byId("x").constructor && knobs.folder.id,
    database: knobs.table.constructor === macro.databases.byId("x").constructor && knobs.table.id,
    user: knobs.person.constructor === macro.users.byId("x").constructor && knobs.person.id,
    task: knobs.task.constructor === macro.tasks.byId("x").constructor && knobs.task.id,
    email_thread: knobs.thread.constructor === macro.email.byId("x").constructor && knobs.thread.id,
    chat: knobs.chat.constructor === macro.chats.byId("x").constructor && knobs.chat.id,
    crm_company: knobs.company.constructor === macro.crm.companyById("x").constructor && knobs.company.id,
    crm_contact: knobs.contact.constructor === macro.crm.contactById("x").constructor && knobs.contact.id,
    initiative: knobs.initiative.constructor === macro.initiatives.byId("x").constructor && knobs.initiative.id,
    days: knobs.days,
  };
}
"#;
    let (_, outcome) = run_unattended(
        &service,
        source,
        unattended(
            "fixture-run-token",
            &[],
            serde_json::json!({ "knobs": knobs }),
            true,
        ),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        value,
        serde_json::json!({
            "channel": "c1", "document": "d1", "project": "p1", "database": "db1",
            "user": "macro|dana@macro.com", "task": "t1", "email_thread": "e1", "chat": "a1",
            "crm_company": "co1", "crm_contact": "ct1", "initiative": "i1", "days": 7,
        })
    );
    service.shutdown().await;
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn real_sdk_company_logo_upload_runs_without_timers() {
    let (_root, service) = setup(Limits::default()).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let mut server = tokio::spawn(async move {
        // 1. Reserve static file upload URL.
        let (mut reserve, _) = listener.accept().await.unwrap();
        let reserve_req = read_request(&mut reserve).await;
        assert!(reserve_req.starts_with("PUT /api/file "), "{reserve_req}");
        respond(
            &mut reserve,
            &format!(
                r#"{{"id":"logo-1","upload_url":"http://{address}/upload/logo-1","file_location":"http://{address}/file/logo-1"}}"#
            ),
        )
        .await;

        // 2. Direct S3 PUT of the image bytes.
        let (mut upload, _) = listener.accept().await.unwrap();
        let mut raw = Vec::new();
        loop {
            let mut buf = [0u8; 4096];
            let n = upload.read(&mut buf).await.unwrap();
            assert_ne!(n, 0);
            raw.extend_from_slice(&buf[..n]);
            if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&raw[..end]);
                let length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or_default();
                if raw.len() >= end + 4 + length {
                    assert!(headers.starts_with("PUT /upload/logo-1 "), "{headers}");
                    assert_eq!(&raw[end + 4..end + 4 + length], &[0x89, 0x50, 0x4e, 0x47]);
                    break;
                }
            }
        }
        upload
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();

        // 3. Company.setLogo sends PUT /crm/companies/{id}/logo directly without polling metadata.
        let (mut set_logo, _) = listener.accept().await.unwrap();
        let set_logo_req = read_request(&mut set_logo).await;
        assert!(
            set_logo_req.starts_with("PUT /crm/companies/company-1/logo "),
            "{set_logo_req}"
        );
        assert!(
            set_logo_req.ends_with(r#"{"source":"file","fileId":"logo-1"}"#),
            "{set_logo_req}"
        );
        set_logo
            .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
    });
    let environment = RunEnvironment {
        token: "fixture-run-token".into(),
        session_id: Some(uuid::Uuid::from_u128(1)),
        execution_id: Some(uuid::Uuid::from_u128(2)),
        endpoints: SdkEndpoints {
            hosts: BTreeMap::from([
                ("static-files".into(), format!("http://{address}")),
                ("storage".into(), format!("http://{address}")),
            ]),
            web_app_url: "https://app.example.test".into(),
        },
        unattended: None,
        sdk_language: false,
    };
    let source = r#"
export async function main({ macro }) {
  const image = await macro.images.upload(new Uint8Array([0x89, 0x50, 0x4e, 0x47]), {
    fileName: 'logo.png',
    contentType: 'image/png',
  });
  await macro.crm.companyById('company-1').setLogo(image);
  return { data: { uploadedId: image.id } };
}
"#;
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 5000,
                    module: None,
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await;
    let Outcome::Succeeded { value } = outcome else {
        server.abort();
        let _ = server.await;
        service.shutdown().await;
        panic!("expected ExecuteCode logo upload to succeed without timers, got {outcome:?}");
    };
    match tokio::time::timeout(Duration::from_secs(5), &mut server).await {
        Ok(result) => result.unwrap(),
        Err(_) => {
            server.abort();
            let _ = server.await;
            service.shutdown().await;
            panic!("mock upload server did not finish within 5s");
        }
    }
    assert_eq!(
        value,
        serde_json::json!({ "data": { "uploadedId": "logo-1" } })
    );
    service.shutdown().await;
}

/// The process-boundary suite (`deno::suite`) through the direct launcher;
/// the code execution service runs it through its sandbox.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn the_launcher_suite_passes_through_the_direct_launcher() {
    let root = tempfile::tempdir().unwrap();
    let deno = deno_binary().await;
    super::suite::run(|| {
        let deno = deno.clone();
        let scratch = root.path().to_owned();
        async move {
            DirectLauncher::new(deno, scratch, super::suite::HEAP_MB)
                .await
                .unwrap()
        }
    })
    .await;
}
