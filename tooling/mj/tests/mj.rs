//! The mj binary end to end, against a fake OTLP/HTTP receiver.

use std::process::Command;
use std::sync::mpsc;

use serde_json::Value;

/// One request the fake collector received.
struct Received {
    path: String,
    body: Value,
}

/// Answers every request 200 and hands it to the test.
fn fake_collector() -> (String, mpsc::Receiver<Received>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr().to_ip().unwrap());
    let (sender, receiver) = mpsc::channel();

    std::thread::spawn(move || {
        for mut request in server.incoming_requests() {
            let mut body = String::new();
            request.as_reader().read_to_string(&mut body).unwrap();
            let received = Received {
                path: request.url().to_string(),
                body: serde_json::from_str(&body).unwrap(),
            };
            request
                .respond(tiny_http::Response::from_string("{}"))
                .unwrap();
            if sender.send(received).is_err() {
                break;
            }
        }
    });
    (url, receiver)
}

/// mj with a private state directory, no user systemd (so it runs plainly,
/// as in CI) and no outer mj or trace.
fn mj(collector_url: &str, state: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mj"));
    command
        .env("OVERRIDE_MJ_COLLECTOR_URL", collector_url)
        .env("XDG_STATE_HOME", state)
        .env("XDG_RUNTIME_DIR", state)
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env_remove("MJ_ACTIVE")
        .env_remove("TRACEPARENT")
        .env_remove("RUSTC_WRAPPER");
    command
}

/// mj exits only after the collector answered, and the collector passes a
/// request on before answering, so everything has arrived once mj is done.
fn receive_all(receiver: &mpsc::Receiver<Received>) -> Vec<Received> {
    receiver.try_iter().collect()
}

fn spans(received: &[Received]) -> Vec<&Value> {
    received
        .iter()
        .filter(|request| request.path == "/v1/traces")
        .map(|request| &request.body["resourceSpans"][0]["scopeSpans"][0]["spans"][0])
        .collect()
}

fn metric_names(received: &[Received]) -> Vec<String> {
    received
        .iter()
        .filter(|request| request.path == "/v1/metrics")
        .flat_map(|request| {
            request.body["resourceMetrics"][0]["scopeMetrics"][0]["metrics"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .map(|metric| metric["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn nested_mj_adds_a_child_span_and_no_metrics() {
    let (url, receiver) = fake_collector();
    let state = tempfile::tempdir().unwrap();
    let mj_path = env!("CARGO_BIN_EXE_mj");

    let status = mj(&url, state.path())
        .args(["--name", "outer", "--label", "case=nested", "--"])
        .args([mj_path, "--name", "inner", "--", "sh", "-c", "exit 3"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(3));

    let received = receive_all(&receiver);
    let spans = spans(&received);
    assert_eq!(spans.len(), 2);
    let inner = spans
        .iter()
        .find(|span| span["name"] == "mj.inner")
        .unwrap();
    let outer = spans
        .iter()
        .find(|span| span["name"] == "mj.outer")
        .unwrap();
    assert_eq!(inner["traceId"], outer["traceId"]);
    assert_eq!(inner["parentSpanId"], outer["spanId"]);
    assert!(outer.get("parentSpanId").is_none());
    assert_eq!(outer["status"]["code"], 2);

    let names = metric_names(&received);
    assert_eq!(
        names,
        vec![
            // Sent at start.
            "mj.host.running",
            "mj.command.running",
            // Sent at the end, by the outer run only.
            "mj.command.duration",
            "mj.command.cpu.time",
            "mj.command.parallelism",
            "mj.command.runs",
            "mj.command.memory.peak",
            "mj.command.failures",
            "mj.host.running",
            "mj.command.running",
        ]
    );
}

#[test]
fn metrics_carry_only_bounded_labels() {
    let (url, receiver) = fake_collector();
    let state = tempfile::tempdir().unwrap();

    let status = mj(&url, state.path())
        .args([
            "--",
            "sh",
            "-c",
            "true",
            "free text that must stay on the span",
        ])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));

    let received = receive_all(&receiver);
    let runs = received
        .iter()
        .filter(|request| request.path == "/v1/metrics")
        .flat_map(|request| {
            request.body["resourceMetrics"][0]["scopeMetrics"][0]["metrics"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .find(|metric| metric["name"] == "mj.command.runs")
        .unwrap();
    let point = &runs["sum"]["dataPoints"][0];
    let label_keys: Vec<&str> = point["attributes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|attribute| attribute["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        label_keys,
        vec!["name", "host", "user", "agent", "exit_class"]
    );
    assert_eq!(point["attributes"][0]["value"]["stringValue"], "sh-true");
    assert_eq!(runs["sum"]["aggregationTemporality"], 1);

    let span = spans(&received)[0];
    let arguments = span["attributes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|attribute| attribute["key"] == "process.command_args")
        .unwrap();
    assert_eq!(
        arguments["value"]["arrayValue"]["values"][3]["stringValue"],
        "free text that must stay on the span"
    );
}

#[test]
fn a_signalled_command_exits_128_plus_the_signal() {
    let state = tempfile::tempdir().unwrap();

    let status = mj("http://127.0.0.1:9", state.path())
        .args(["--name", "killed", "--", "sh", "-c", "kill -INT $$"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(130));
}

#[test]
fn a_dropped_export_is_reported_by_the_next_one() {
    let state = tempfile::tempdir().unwrap();

    // Nothing listens on port 9: the export fails fast and is counted.
    let status = mj("http://127.0.0.1:9", state.path())
        .args(["--name", "first", "--", "true"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(state.path().join("mj/dropped-exports")).unwrap(),
        "1"
    );

    // The failure backs off; clear it to reach the working collector.
    std::fs::remove_file(state.path().join("mj/unreachable-until")).unwrap();
    let (url, receiver) = fake_collector();
    mj(&url, state.path())
        .args(["--name", "second", "--", "true"])
        .status()
        .unwrap();

    let names = metric_names(&receive_all(&receiver));
    assert!(
        names.contains(&"mj.export.dropped".to_string()),
        "{names:?}"
    );
    assert_eq!(
        std::fs::read_to_string(state.path().join("mj/dropped-exports")).unwrap(),
        "0"
    );
}
