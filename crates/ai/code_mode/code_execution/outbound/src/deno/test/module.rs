//! Real-process tests of a program with a module: the module's worker, the
//! plain-data boundary and the module proxy.

use super::*;
use public_address::AddressPolicy;
use std::collections::HashMap;

/// A runner whose modules reach what `policy` allows.
async fn setup_with(
    limits: Limits,
    policy: Option<ModuleEgressPolicy>,
) -> (tempfile::TempDir, ExecutionService) {
    let root = tempfile::tempdir().unwrap();
    let binary = Command::new("which").arg("deno").output().await.unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    let binary = PathBuf::from(String::from_utf8(binary.stdout).unwrap().trim());
    let mut runner = DenoRunner::new(binary, root.path().to_owned(), 128)
        .await
        .unwrap();
    if let Some(policy) = policy {
        runner = runner.with_module_egress(policy);
    }
    (
        root,
        ExecutionService::new(Arc::new(runner), Arc::new(Unchecked), limits).unwrap(),
    )
}

async fn run_with_module(
    service: &ExecutionService,
    source: &str,
    module: &str,
    environment: RunEnvironment,
    timeout_ms: u64,
) -> (Vec<ExecutionEvent>, Outcome) {
    collect(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms,
                    module: Some(module.into()),
                    approved_methods: None,
                },
                environment,
            )
            .unwrap(),
    )
    .await
}

fn succeeded(outcome: Outcome) -> serde_json::Value {
    match outcome {
        Outcome::Succeeded { value } => value,
        other => panic!("{other:?}"),
    }
}

/// The program calls the module's exported functions with plain data and
/// gets plain data back; the module's TypeScript and its logs work, and a
/// name it doesn't export fails naming those it does.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_program_calls_its_modules_functions() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    let module = r#"
import Handlebars from "handlebars";
interface Person { name: string }
export function render(person: Person): string {
  console.log("rendering", person.name);
  return Handlebars.compile("Hi {{name}}")(person);
}
export async function add(a: number, b: number) { return {sum: a + b, list: [a, b, null]}; }
export function nothing() {}
export const notAFunction = 1;
"#;
    let source = r#"
export async function main({ module }) {
  const text = await module.render({ name: "Ada" });
  const added = await module.add(2, 3);
  const nothing = await module.nothing();
  let missing;
  try { await module.missing(); } catch (error) { missing = String(error); }
  return { data: { text, added, nothing, missing, thenable: typeof module.then } };
}
"#;
    let (events, outcome) =
        run_with_module(&service, source, module, RunEnvironment::default(), 20_000).await;
    let value = succeeded(outcome);
    assert_eq!(value["data"]["text"], "Hi Ada");
    assert_eq!(
        value["data"]["added"],
        serde_json::json!({"sum": 5, "list": [2, 3, null]})
    );
    assert_eq!(value["data"]["nothing"], serde_json::Value::Null);
    assert_eq!(value["data"]["thenable"], "undefined");
    let missing = value["data"]["missing"].as_str().unwrap();
    assert!(
        missing.contains("exports no function \"missing\"")
            && missing.contains("it exports add, nothing, render."),
        "{missing}"
    );
    assert!(
        events.iter().any(|event| matches!(&event.kind,
            EventKind::Log { message, .. } if message == "module: rendering Ada")),
        "{events:?}"
    );
    service.shutdown().await;
}

/// A module imports npm packages, which load with its file reads off.
#[tokio::test]
#[ignore = "requires pinned Deno runtime and the npm registry"]
async fn a_module_imports_npm_packages() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    let module = r#"
import ms from "npm:ms@2.1.3";
export function duration(text: string) { return ms(text); }
"#;
    let source = r#"
export async function main({ module }) {
  return { data: await module.duration("2 days") };
}
"#;
    let (_, outcome) =
        run_with_module(&service, source, module, RunEnvironment::default(), 25_000).await;
    assert_eq!(succeeded(outcome)["data"], 172_800_000);
    service.shutdown().await;
}

/// Only plain data crosses, both ways: an SDK object, a function, a class
/// instance, a cycle or a number JSON can't hold is refused before it is
/// sent, and so is a module's result of the same kinds.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn only_plain_data_crosses_both_ways() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    let module = r#"
export function echo(value: unknown) { return value; }
export function date() { return new Date(0); }
export function fn() { return { nested: [() => 1] }; }
export function instance() { return new (class Secret { token = "x" })(); }
export function map() { return new Map(); }
export function undef() { return { a: undefined, b: [undefined] }; }
"#;
    let source = r#"
export async function main({ macro, module }) {
  const refused = async (call) => { try { await call(); return "sent"; } catch (error) { return String(error); } };
  const cyclic = {}; cyclic.self = cyclic;
  return { data: {
    handle: await refused(() => module.echo(macro.documents.byId("document-id"))),
    sdk: await refused(() => module.echo(macro)),
    fn: await refused(() => module.echo({ f: () => 1 })),
    date: await refused(() => module.echo(new Date(0))),
    cyclic: await refused(() => module.echo(cyclic)),
    infinite: await refused(() => module.echo(Infinity)),
    proto: await module.echo(JSON.parse('{"__proto__": {"polluted": true}, "ok": 1}')),
    returnedDate: await refused(() => module.date()),
    returnedFn: await refused(() => module.fn()),
    returnedInstance: await refused(() => module.instance()),
    returnedMap: await refused(() => module.map()),
    undef: await module.undef(),
    polluted: ({}).polluted ?? null,
  } };
}
"#;
    let (_, outcome) = run_with_module(
        &service,
        source,
        module,
        RunEnvironment {
            endpoints: SdkEndpoints {
                hosts: BTreeMap::from([("cognition".into(), "http://127.0.0.1:9".into())]),
                ..SdkEndpoints::default()
            },
            ..RunEnvironment::default()
        },
        20_000,
    )
    .await;
    let value = succeeded(outcome);
    let data = &value["data"];
    let says = |field: &str, text: &str| {
        let message = data[field].as_str().unwrap_or_default();
        assert!(
            message.contains(text) && message.contains("only plain data"),
            "{field}: {message}"
        );
    };
    says("handle", "module.echo's arguments[0] is a ");
    says("sdk", "module.echo's arguments[0] is a ");
    says("fn", "module.echo's arguments[0].f is a function");
    says("date", "module.echo's arguments[0] is a Date");
    says("cyclic", "module.echo's arguments[0].self contains itself");
    says("infinite", "the number Infinity");
    says("returnedDate", "What module.date returned is a Date");
    says(
        "returnedFn",
        "What module.fn returned.nested[0] is a function",
    );
    says(
        "returnedInstance",
        "What module.instance returned is a Secret",
    );
    says("returnedMap", "What module.map returned is a Map");
    assert_eq!(
        data["proto"],
        serde_json::json!({"__proto__": {"polluted": true}, "ok": 1})
    );
    assert_eq!(data["polluted"], serde_json::Value::Null);
    assert_eq!(data["undef"], serde_json::json!({"b": [null]}));
    service.shutdown().await;
}

/// A local stand-in for a host that answers `body` to every request,
/// counting the requests it took. (Only requests: another test may probe
/// a port it was given before and this one reuses.)
async fn stand_in(
    address: &str,
    body: &'static str,
) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let listener = TcpListener::bind(address).await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let accepted = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = accepted.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let counter = counter.clone();
            tokio::spawn(async move {
                let request = read_request(&mut stream).await;
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if let Some(target) = request
                    .lines()
                    .next()
                    .and_then(|line| line.split(' ').nth(1))
                    .and_then(|path| path.strip_prefix("/redirect?to="))
                {
                    let response = format!(
                        "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    stream.write_all(response.as_bytes()).await.unwrap();
                } else {
                    respond(&mut stream, body).await;
                }
            });
        }
    });
    (address, accepted)
}

/// Every way a module could open a connection: only its fetch, through the
/// proxy, gets out.
const MODULE_PROBES: &str = r#"
import config from "./module_config.json" with { type: "json" };
const attempt = async (call) => { try { return `ok: ${await call()}`; } catch (error) { return String(error); } };
const nested = (expression: string) => new Promise((resolve, reject) => {
  const worker = new Worker(`data:text/javascript,${encodeURIComponent(`try { postMessage("ok: " + await ${expression}); } catch (error) { postMessage(String(error)); }`)}`, { type: "module" });
  worker.onmessage = (event) => { worker.terminate(); resolve(event.data); };
  worker.onerror = (event) => { event.preventDefault(); reject(new Error(event.message)); };
});
export async function probe(allowed: string, macroHost: string, macroAddress: string) {
  return {
    allowed: await attempt(async () => (await fetch(`http://${allowed}/hello`)).text()),
    redirected: await attempt(async () => { const response = await fetch(`http://${allowed}/redirect?to=http://${allowed}/hello`); return `${response.redirected} ${response.url} ${await response.text()}`; }),
    macroByName: await attempt(async () => (await fetch(`http://${macroHost}/`)).status),
    macroByAddress: await attempt(async () => (await fetch(`http://${macroAddress}/`)).status),
    redirectToMacro: await attempt(async () => (await fetch(`http://${allowed}/redirect?to=http://${macroHost}/`)).status),
    connect: await attempt(async () => { const [host, port] = allowed.split(":"); (await Deno.connect({ hostname: host, port: Number(port) })).close(); return "connected"; }),
    websocket: await attempt(() => new Promise((resolve, reject) => { const socket = new WebSocket(`ws://${allowed}/`); socket.onopen = () => resolve("open"); socket.onerror = (event) => reject(new Error(`websocket: ${event.message ?? "error"}`)); })),
    nodeNet: await attempt(async () => { const net = await import("node:net"); return await new Promise((resolve, reject) => { const [host, port] = allowed.split(":"); const socket = net.connect(Number(port), host); socket.on("connect", () => resolve("connected")); socket.on("error", reject); }); }),
    // A nested worker has a fetch of its own, and the worker's permissions.
    nestedDirect: await attempt(() => nested(`(async () => (await fetch("http://${allowed}/hello")).status)()`)),
    nestedForgedTarget: await attempt(() => nested(`(async () => (await fetch("http://${config.proxy}/", { headers: { "${config.targetHeader}": "http://${macroHost}/" } })).status)()`)),
    proxyAddress: config.proxy,
  };
}
"#;

/// A module reaches the internet only through its proxy, never a Macro host:
/// not by name, not by an address a Macro name resolves to, not through a
/// redirect, and not around the proxy (sockets, WebSocket, node:net). The
/// program can't reach the proxy, and Macro's stand-in sees no connection.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_module_reaches_the_internet_but_not_macro() {
    // Any address, so loopback stand-ins work; `macro.test` is the Macro
    // host, `outside.test` the internet.
    let policy = ModuleEgressPolicy::new(["macro.test".to_owned()], AddressPolicy::AnyAddress)
        .resolving_from(
            HashMap::from([
                (
                    "outside.test".to_owned(),
                    vec!["127.0.0.2".parse().unwrap()],
                ),
                ("macro.test".to_owned(), vec!["127.0.0.1".parse().unwrap()]),
            ]),
            HashMap::new(),
        );
    let (_root, service) = setup_with(Limits::default(), Some(policy)).await;
    let (outside, _) = stand_in("127.0.0.2:0", "hello from outside").await;
    let allowed = format!("outside.test:{}", outside.rsplit(':').next().unwrap());
    let (macro_address, macro_connections) = stand_in("127.0.0.1:0", "{}").await;
    let macro_port = macro_address.rsplit(':').next().unwrap().to_owned();
    let macro_host = format!("macro.test:{macro_port}");
    let source = format!(
        r#"
export async function main({{ module }}) {{
  const probes = await module.probe("{allowed}", "{macro_host}", "{macro_address}");
  let programToProxy;
  try {{ await fetch(`http://${{probes.proxyAddress}}/`); programToProxy = "sent"; }} catch (error) {{ programToProxy = String(error); }}
  let programToInternet;
  try {{ await fetch("http://{allowed}/hello"); programToInternet = "sent"; }} catch (error) {{ programToInternet = String(error); }}
  return {{ data: {{ ...probes, programToProxy, programToInternet }} }};
}}
"#
    );
    let (_, outcome) = run_with_module(
        &service,
        &source,
        MODULE_PROBES,
        RunEnvironment::default(),
        20_000,
    )
    .await;
    let value = succeeded(outcome);
    let data = &value["data"];
    let field = |name: &str| data[name].as_str().unwrap_or_default().to_owned();
    assert_eq!(field("allowed"), "ok: hello from outside");
    assert_eq!(
        field("redirected"),
        format!("ok: true http://{allowed}/hello hello from outside")
    );
    for refused in ["macroByName", "redirectToMacro"] {
        assert!(
            field(refused).contains("was refused: a module can't reach Macro"),
            "{refused}: {}",
            field(refused)
        );
    }
    assert!(
        field("macroByAddress").contains("was refused: a module must name the host"),
        "{}",
        field("macroByAddress")
    );
    for denied in [
        "connect",
        "websocket",
        "nodeNet",
        "programToProxy",
        "programToInternet",
    ] {
        let message = field(denied);
        assert!(
            message.contains("NotCapable") || message.contains("unavailable"),
            "{denied}: {message}"
        );
    }
    assert!(
        field("nestedDirect").contains("NotCapable"),
        "{}",
        field("nestedDirect")
    );
    assert_eq!(field("nestedForgedTarget"), "ok: ok: 403");
    assert_eq!(
        macro_connections.load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    service.shutdown().await;
}

/// With public addresses only (as deployed), a module can't reach private,
/// loopback or link-local addresses: not by literal (no literal passes), and
/// not by a name resolving there.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_module_cannot_reach_private_addresses() {
    let policy = ModuleEgressPolicy::new(Vec::<String>::new(), AddressPolicy::PublicOnly)
        .resolving_from(
            HashMap::from([
                (
                    "private.test".to_owned(),
                    vec!["127.0.0.2".parse().unwrap()],
                ),
                (
                    "metadata.test".to_owned(),
                    vec!["169.254.169.254".parse().unwrap()],
                ),
            ]),
            HashMap::new(),
        );
    let (_root, service) = setup_with(Limits::default(), Some(policy)).await;
    let (private, connections) = stand_in("127.0.0.2:0", "private").await;
    let port = private.rsplit(':').next().unwrap();
    let module = r#"
const attempt = async (url: string) => { try { return `ok: ${(await fetch(url)).status}`; } catch (error) { return String(error); } };
export async function probe(urls: string[]) { return Promise.all(urls.map(attempt)); }
"#;
    let source = format!(
        r#"
export async function main({{ module }}) {{
  return {{ data: await module.probe(["http://private.test:{port}/", "http://metadata.test/latest/meta-data/", "http://{private}/", "http://169.254.169.254/latest/meta-data/", "http://[::1]:{port}/", "http://10.0.0.1/"]) }};
}}
"#
    );
    let (_, outcome) =
        run_with_module(&service, &source, module, RunEnvironment::default(), 20_000).await;
    let value = succeeded(outcome);
    let results = value["data"].as_array().unwrap();
    for (index, result) in results.iter().enumerate() {
        let expected = if index < 2 {
            "reaches only the public internet"
        } else {
            "must name the host"
        };
        assert!(result.as_str().unwrap().contains(expected), "{result}");
    }
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 0);
    service.shutdown().await;
}

/// The module's worker holds no credential and can't get one: no
/// environment, files, stdin, subprocesses or system information, no wider
/// permissions for itself or a worker it starts, and nothing of the
/// program's realm.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_module_has_no_credentials_files_or_environment() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    let module = r#"
const attempt = async (call: () => unknown) => { try { return `ok: ${String(await call())}`; } catch (error) { return String(error); } };
const spawn = (permissions: unknown) => new Promise((resolve, reject) => {
  const worker = new Worker(`data:text/javascript,postMessage(Deno.env.get("HOME") ?? "none")`, { type: "module", deno: { permissions } } as WorkerOptions);
  worker.onmessage = (event) => resolve(event.data);
  worker.onerror = (event) => { event.preventDefault(); reject(new Error(event.message)); };
});
export async function probe() {
  const states: Record<string, string> = {};
  for (const name of ["env", "read", "write", "run", "ffi", "sys", "import"] as const) {
    states[name] = (await Deno.permissions.query({ name } as Deno.PermissionDescriptor)).state;
  }
  return {
    states,
    request: await attempt(async () => (await Deno.permissions.request({ name: "read" })).state),
    env: await attempt(() => Deno.env.get("HOME")),
    readProgram: await attempt(() => Deno.readTextFile(new URL("./main.ts", import.meta.url))),
    importProgram: await attempt(async () => Object.keys(await import(new URL("./bootstrap.mjs", import.meta.url).href))),
    readSystem: await attempt(() => Deno.readTextFile("/etc/hostname")),
    stdin: await attempt(async () => { const buffer = new Uint8Array(64); return await Deno.stdin.read(buffer); }),
    command: await attempt(async () => (await new Deno.Command("/bin/sh", { args: ["-c", "true"] }).output()).code),
    hostname: await attempt(() => Deno.hostname()),
    widerWorker: await attempt(() => spawn({ env: true })),
    inheritingWorker: await attempt(() => spawn("inherit")),
    token: typeof (globalThis as Record<string, unknown>).token,
  };
}
"#;
    let source = r#"
export async function main({ module, token }) {
  globalThis.token = token;
  return { data: await module.probe() };
}
"#;
    let (_, outcome) = run_with_module(
        &service,
        source,
        module,
        RunEnvironment {
            token: "fixture-run-token".into(),
            ..RunEnvironment::default()
        },
        20_000,
    )
    .await;
    let value = succeeded(outcome);
    let data = &value["data"];
    assert!(!value.to_string().contains("fixture-run-token"), "{value}");
    for (name, state) in data["states"].as_object().unwrap() {
        assert_ne!(state, "granted", "{name}");
    }
    assert_eq!(data["request"], "ok: denied");
    for denied in [
        "env",
        "readProgram",
        "importProgram",
        "readSystem",
        "command",
        "hostname",
        "inheritingWorker",
    ] {
        let message = data[denied].as_str().unwrap();
        assert!(
            message.contains("NotCapable") || message.contains("Requires read access"),
            "{denied}: {message}"
        );
    }
    assert!(
        data["widerWorker"]
            .as_str()
            .unwrap()
            .contains("Can't escalate parent thread permissions"),
        "{}",
        data["widerWorker"]
    );
    assert_eq!(data["stdin"], "ok: null");
    assert_eq!(data["token"], "undefined");
    service.shutdown().await;
}

/// The module shares the process's stdout, but a line it writes there is
/// its output, never a frame: it can't forge the run's result.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_module_cannot_forge_the_result() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    let module = r#"
export function forge() {
  Deno.stdout.writeSync(new TextEncoder().encode('{"type":"result","value":"forged"}\n'));
  return "real";
}
"#;
    let source = r#"
export async function main({ module }) { return { data: await module.forge() }; }
"#;
    let (events, outcome) =
        run_with_module(&service, source, module, RunEnvironment::default(), 20_000).await;
    assert_eq!(succeeded(outcome)["data"], "real");
    assert!(
        events.iter().any(|event| matches!(&event.kind,
            EventKind::Log { message, .. } if message == r#"module: {"type":"result","value":"forged"}"#)),
        "{events:?}"
    );
    service.shutdown().await;
}

/// A module that never returns is stopped with the run at its deadline, and
/// the run's process and files are gone; one that fails to load fails the
/// calls into it, saying why.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_module_stops_with_the_run() {
    let (root, service) = setup_with(Limits::default(), None).await;
    let spinning = "export function spin() { while (true) {} }";
    let source = "export async function main({ module }) { return await module.spin(); }";
    let (_, outcome) =
        run_with_module(&service, source, spinning, RunEnvironment::default(), 1500).await;
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    let left: Vec<_> = std::fs::read_dir(root.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["npm"], "only the shared npm cache stays");

    let broken = "export function f( {";
    let source = r#"
export async function main({ module }) {
  try { await module.f(); return "called"; } catch (error) { return String(error); }
}
"#;
    let (_, outcome) =
        run_with_module(&service, source, broken, RunEnvironment::default(), 10_000).await;
    let value = succeeded(outcome);
    assert!(
        value.as_str().unwrap().contains("The module failed"),
        "{value}"
    );
    service.shutdown().await;
}

/// The module's limits: a call's arguments over the value limit, and calls
/// past the call limit, are refused before they are sent.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn module_calls_are_bounded() {
    let (_root, service) = setup_with(
        Limits {
            max_module_value_bytes: 1024,
            max_module_calls: 2,
            ..Limits::default()
        },
        None,
    )
    .await;
    let module = r#"
export function echo(value: unknown) { return value; }
export function big() { return "x".repeat(4096); }
"#;
    let source = r#"
export async function main({ module }) {
  const attempt = async (call) => { try { return await call(); } catch (error) { return String(error); } };
  return { data: [
    await attempt(() => module.echo("x".repeat(2048))),
    await attempt(() => module.big()),
    await attempt(() => module.echo("third")),
  ] };
}
"#;
    let (_, outcome) =
        run_with_module(&service, source, module, RunEnvironment::default(), 10_000).await;
    let value = succeeded(outcome);
    let data = value["data"].as_array().unwrap();
    assert!(
        data[0].as_str().unwrap().contains("at most 1024 bytes"),
        "{}",
        data[0]
    );
    assert!(
        data[1].as_str().unwrap().contains("at most 1024 bytes"),
        "{}",
        data[1]
    );
    assert!(
        data[2].as_str().unwrap().contains("more than 2 times"),
        "{}",
        data[2]
    );
    service.shutdown().await;
}

/// Starting the module takes nothing from the program: it still reaches its
/// SDK host, directly or through a proxied run's forwarder, with the mark.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_program_with_a_module_still_reaches_its_sdk_host() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    for egress in [Egress::Direct, Egress::Proxied] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_request(&mut stream).await;
            respond(&mut stream, r#"{"from":"sdk host"}"#).await;
            request
        });
        let source = r#"
export async function main({ hosts, module }) {
  const shout = await module.shout("hi");
  const response = await fetch(`${hosts.cognition}/reached`);
  return { data: { shout, body: await response.json() } };
}
"#;
        let module = "export function shout(text: string) { return text.toUpperCase(); }";
        let environment = RunEnvironment {
            token: "fixture-run-token".into(),
            endpoints: SdkEndpoints {
                hosts: BTreeMap::from([("cognition".into(), host.clone())]),
                ..SdkEndpoints::default()
            },
            egress,
            ..RunEnvironment::default()
        };
        let (_, outcome) = run_with_module(&service, source, module, environment, 20_000).await;
        assert_eq!(
            succeeded(outcome)["data"],
            serde_json::json!({"shout": "HI", "body": {"from": "sdk host"}}),
            "{egress:?}"
        );
        let request = server.await.unwrap().to_ascii_lowercase();
        assert!(request.starts_with("get /reached "), "{request}");
        assert!(
            request.contains("x-macro-code-execution: 1\r\n"),
            "{request}"
        );
    }
    service.shutdown().await;
}

/// A program with a module type-checks with `module` in its context, its
/// functions returning promises; one without a module has no `module`.
/// The module itself isn't checked: a type error in it still runs.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn the_program_is_checked_with_its_module_typed() {
    let (_root, service) = checked_service().await;
    let source = r#"export async function main({ module }: CodeContext) {
  const text: string = await module.render({ name: "Ada" });
  return { data: text };
}
"#;
    let module = r#"export function render(person: { name: string }): string { const wrong: number = "x"; return `Hi ${person.name}`; }"#;
    let (_, outcome) =
        run_with_module(&service, source, module, RunEnvironment::default(), 20_000).await;
    assert_eq!(succeeded(outcome)["data"], "Hi Ada");
    // A result is a promise, not the value.
    let unawaited = r#"export async function main({ module }: CodeContext) {
  const text: string = module.render({ name: "Ada" });
  return { data: text };
}
"#;
    let (_, outcome) = run_with_module(
        &service,
        unawaited,
        module,
        RunEnvironment::default(),
        20_000,
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Compile && error.message.contains("TS2322")),
        "{outcome:?}"
    );
    // Without a module there is no `module`.
    let (_, outcome) = run(&service, source, 20_000).await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Compile && error.message.contains("TS2339")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

/// A module's static imports load before its worker's permissions apply,
/// with the run's own (its scratch directory only): a file outside it fails
/// the module's load.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_module_cannot_import_files_outside_its_run() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.json");
    std::fs::write(&secret, r#"{"secret": "fixture-secret"}"#).unwrap();
    let module = format!(
        "import secret from \"file://{}\" with {{ type: \"json\" }};\nexport function read() {{ return secret; }}\n",
        secret.display()
    );
    let source = r#"
export async function main({ module }) {
  try { return await module.read(); } catch (error) { return String(error); }
}
"#;
    let (_, outcome) =
        run_with_module(&service, source, &module, RunEnvironment::default(), 10_000).await;
    let value = succeeded(outcome);
    let message = value.as_str().unwrap();
    assert!(
        message.contains("The module failed") && message.contains("Requires read access"),
        "{message}"
    );
    assert!(!message.contains("fixture-secret"));
    service.shutdown().await;
}

/// The module's worker has its own heap, limited as the program's is; one
/// that outgrows it ends the run with the memory limit, naming the module.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_modules_memory_is_limited() {
    let (_root, service) = setup_with(Limits::default(), None).await;
    let module = "export function hog() { const kept = []; for (;;) kept.push(new Array(1_000_000).fill(1)); }";
    let source = "export async function main({ module }) { return await module.hog(); }";
    let (_, outcome) =
        run_with_module(&service, source, module, RunEnvironment::default(), 20_000).await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Limit
            && error.message.contains("ran out of memory")
            && error.message.contains("its module")),
        "{outcome:?}"
    );
    service.shutdown().await;
}

/// Without Macro's service URLs (read at startup) the runner still starts:
/// a program with a module is refused, and one without runs as before.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn without_a_module_egress_policy_only_module_runs_are_refused() {
    let root = tempfile::tempdir().unwrap();
    let binary = Command::new("which").arg("deno").output().await.unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    let binary = PathBuf::from(String::from_utf8(binary.stdout).unwrap().trim());
    let mut runner = DenoRunner::new(binary, root.path().to_owned(), 128)
        .await
        .unwrap();
    runner.module_egress = None;
    let service =
        ExecutionService::new(Arc::new(runner), Arc::new(Unchecked), Limits::default()).unwrap();
    let source = "export async function main({ module }) { return { data: await module.one() }; }";
    let (_, outcome) = run_with_module(
        &service,
        source,
        "export function one() { return 1; }",
        RunEnvironment::default(),
        20_000,
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Failed { error } if error.code == FailureCode::Internal),
        "{outcome:?}"
    );
    let (_, outcome) = collect(
        service
            .execute(
                ExecuteRequest {
                    source: "export async function main() { return { data: 1 }; }".into(),
                    timeout_ms: 20_000,
                    module: None,
                    approved_methods: None,
                },
                RunEnvironment::default(),
            )
            .unwrap(),
    )
    .await;
    assert_eq!(succeeded(outcome)["data"], 1);
    service.shutdown().await;
}
