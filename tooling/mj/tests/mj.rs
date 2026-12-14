//! The mj binary end to end, against a fake OTLP/HTTP receiver.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;

use opentelemetry_proto::tonic::collector::metrics::v1::ExportMetricsServiceRequest;
use opentelemetry_proto::tonic::collector::trace::v1::ExportTraceServiceRequest;
use opentelemetry_proto::tonic::common::v1::any_value;
use opentelemetry_proto::tonic::metrics::v1::{Metric, metric};
use opentelemetry_proto::tonic::trace::v1::Span;
use prost::Message;

/// One request the fake collector received.
struct Received {
    path: String,
    authorization: Option<String>,
    stray_header: bool,
    body: Vec<u8>,
}

/// Answers every request 200 and hands it to the test.
fn fake_collector() -> (String, mpsc::Receiver<Received>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr().to_ip().unwrap());
    let (sender, receiver) = mpsc::channel();

    std::thread::spawn(move || {
        for mut request in server.incoming_requests() {
            let mut compressed = Vec::new();
            request.as_reader().read_to_end(&mut compressed).unwrap();
            let gzip = request
                .headers()
                .iter()
                .any(|header| header.field.equiv("content-encoding") && header.value == "gzip");
            assert!(gzip, "mj sends gzip bodies");
            let mut body = Vec::new();
            flate2::read::GzDecoder::new(compressed.as_slice())
                .read_to_end(&mut body)
                .unwrap();
            let authorization = request
                .headers()
                .iter()
                .find(|header| header.field.equiv("authorization"))
                .map(|header| header.value.to_string());
            let stray_header = request
                .headers()
                .iter()
                .any(|header| header.field.equiv("x-api-key"));
            let received = Received {
                path: request.url().to_string(),
                authorization,
                stray_header,
                body,
            };
            request.respond(tiny_http::Response::empty(200)).unwrap();
            if sender.send(received).is_err() {
                break;
            }
        }
    });
    (url, receiver)
}

const TEST_TOKEN: &str = "test-token-0123456789abcdef0123456789abcdef";

/// mj with private settings pointing at `collector_url`, a private state
/// directory, no user systemd (so it runs plainly, as in CI) and no outer mj
/// or trace.
fn mj(collector_url: &str, state: &Path) -> Command {
    let config = state.join("config");
    std::fs::create_dir_all(config.join("macro")).unwrap();
    let settings = config.join("macro/local-telemetry.toml");
    std::fs::write(
        &settings,
        format!(
            "endpoint = \"{collector_url}\"\ntoken = \"{TEST_TOKEN}\"\nmachine = \"test-box\"\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(
        &settings,
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    )
    .unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_mj"));
    command
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", state)
        .env("XDG_RUNTIME_DIR", state)
        .env("MACRO_LOCAL_TELEMETRY", "on")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env_remove("MJ_ACTIVE")
        .env_remove("TRACEPARENT")
        .env_remove("RUSTC_WRAPPER")
        .env_remove("OTEL_EXPORTER_OTLP_ENDPOINT")
        // Headers meant for another collector must not reach this one.
        .env(
            "OTEL_EXPORTER_OTLP_HEADERS",
            "authorization=Bearer other,x-api-key=other",
        )
        .env("OTEL_EXPORTER_OTLP_COMPRESSION", "zstd");
    command
}

/// mj exits only after the collector answered, and the collector passes a
/// request on before answering, so everything has arrived once mj is done.
fn receive_all(receiver: &mpsc::Receiver<Received>) -> Vec<Received> {
    receiver.try_iter().collect()
}

fn spans(received: &[Received]) -> Vec<Span> {
    received
        .iter()
        .filter(|request| request.path == "/v1/traces")
        .flat_map(|request| {
            ExportTraceServiceRequest::decode(request.body.as_slice())
                .unwrap()
                .resource_spans
        })
        .flat_map(|resource| resource.scope_spans)
        .flat_map(|scope| scope.spans)
        .collect()
}

fn metrics(received: &[Received]) -> Vec<Metric> {
    received
        .iter()
        .filter(|request| request.path == "/v1/metrics")
        .flat_map(|request| {
            ExportMetricsServiceRequest::decode(request.body.as_slice())
                .unwrap()
                .resource_metrics
        })
        .flat_map(|resource| resource.scope_metrics)
        .flat_map(|scope| scope.metrics)
        .collect()
}

fn metric_names(received: &[Received]) -> Vec<String> {
    let mut names: Vec<String> = metrics(received)
        .into_iter()
        .map(|metric| metric.name)
        .collect();
    names.sort();
    names
}

fn text(value: &Option<opentelemetry_proto::tonic::common::v1::AnyValue>) -> Option<&str> {
    match value.as_ref()?.value.as_ref()? {
        any_value::Value::StringValue(text) => Some(text),
        _ => None,
    }
}

fn int_value(value: &Option<opentelemetry_proto::tonic::common::v1::AnyValue>) -> Option<i64> {
    match value.as_ref()?.value.as_ref()? {
        any_value::Value::IntValue(number) => Some(*number),
        _ => None,
    }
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
    assert!(
        received.iter().all(
            |request| request.authorization.as_deref() == Some(&format!("Bearer {TEST_TOKEN}"))
        )
    );
    assert!(received.iter().all(|request| !request.stray_header));
    let spans = spans(&received);
    assert_eq!(spans.len(), 2);
    let inner = spans.iter().find(|span| span.name == "mj.inner").unwrap();
    let outer = spans.iter().find(|span| span.name == "mj.outer").unwrap();
    assert_eq!(inner.trace_id, outer.trace_id);
    assert_eq!(inner.parent_span_id, outer.span_id);
    assert!(outer.parent_span_id.is_empty());
    // STATUS_CODE_ERROR
    assert_eq!(outer.status.as_ref().unwrap().code, 2);

    let names = metric_names(&received);
    let mut expected = vec![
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
    ];
    expected.sort_unstable();
    assert_eq!(names, expected);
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
    let runs = metrics(&received)
        .into_iter()
        .find(|metric| metric.name == "mj.command.runs")
        .unwrap();
    let Some(metric::Data::Sum(sum)) = runs.data else {
        panic!("mj.command.runs is not a sum");
    };
    // AGGREGATION_TEMPORALITY_DELTA
    assert_eq!(sum.aggregation_temporality, 1);
    let point = &sum.data_points[0];
    let mut label_keys: Vec<&str> = point
        .attributes
        .iter()
        .map(|attribute| attribute.key.as_str())
        .collect();
    label_keys.sort_unstable();
    assert_eq!(
        label_keys,
        vec!["agent", "exit_class", "host", "name", "user"]
    );
    let name = point
        .attributes
        .iter()
        .find(|attribute| attribute.key == "name")
        .unwrap();
    assert_eq!(text(&name.value), Some("sh-true"));
    // The machine as local build telemetry names it, not the hostname.
    let host = point
        .attributes
        .iter()
        .find(|attribute| attribute.key == "host")
        .unwrap();
    assert_eq!(text(&host.value), Some("test-box"));

    let span = &spans(&received)[0];
    let arguments = span
        .attributes
        .iter()
        .find(|attribute| attribute.key == "process.command_args")
        .unwrap();
    let Some(any_value::Value::ArrayValue(values)) = arguments
        .value
        .as_ref()
        .and_then(|value| value.value.as_ref())
    else {
        panic!("process.command_args is not an array");
    };
    assert_eq!(
        text(&Some(values.values[3].clone())),
        Some("free text that must stay on the span")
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
fn a_sigint_sent_to_mj_reaches_the_command() {
    let state = tempfile::tempdir().unwrap();

    // In a process group of its own mj is never its terminal's foreground,
    // as when a script or an agent signals it by pid. The command exits 7 on
    // SIGINT, or 3 if none arrives within about ten seconds.
    let mut child = mj("http://127.0.0.1:9", state.path())
        .args([
            "--name",
            "forwarded",
            "--",
            "sh",
            "-c",
            "trap 'exit 7' INT; echo ready; i=0; \
             while [ $i -lt 200 ]; do sleep 0.05; i=$((i + 1)); done; exit 3",
        ])
        .process_group(0)
        .stdout(Stdio::piped())
        // A background group writing to the terminal could be stopped.
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line, "ready\n");

    // mj learns the command's pid just after starting it, so a signal can
    // come too early once; send until the command has exited.
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        let kill = Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap();
        assert!(kill.success());
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    assert_eq!(status.code(), Some(7));
}

#[test]
fn switched_off_telemetry_sends_nothing() {
    let (url, receiver) = fake_collector();
    let state = tempfile::tempdir().unwrap();

    let status = mj(&url, state.path())
        .env("MACRO_LOCAL_TELEMETRY", "off")
        .args(["--name", "quiet", "--", "true"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    assert!(receive_all(&receiver).is_empty());
    assert!(!state.path().join("mj/dropped-exports").exists());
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

#[test]
fn a_refused_token_is_fetched_again_by_the_next_run() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr().to_ip().unwrap());
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let _ = request.respond(tiny_http::Response::empty(401));
        }
    });
    let state = tempfile::tempdir().unwrap();

    let status = mj(&url, state.path())
        .args(["--name", "refused", "--", "true"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    assert!(state.path().join("mj/token-rejected").exists());
}

#[test]
fn mj_writes_its_own_messages_to_stderr_only() {
    let state = tempfile::tempdir().unwrap();

    let output = mj("http://127.0.0.1:9", state.path())
        .env("MACRO_LOCAL_TELEMETRY", "off")
        .args(["--name", "missing", "--", "mj-test-no-such-program"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(127));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("mj: cannot run mj-test-no-such-program: "),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{stderr}");

    let output = mj("http://127.0.0.1:9", state.path())
        .env("MACRO_LOCAL_TELEMETRY", "off")
        .args(["--", "sh", "-c", "echo out; echo err >&2"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"out\n");
    assert_eq!(output.stderr, b"err\n");
}

#[test]
fn expected_resources_flow_to_span_attributes_without_widening_metric_labels() {
    let (url, receiver) = fake_collector();
    let state = tempfile::tempdir().unwrap();

    let status = mj(&url, state.path())
        .args([
            "--name",
            "sized-build",
            "--cpus",
            "16",
            "--mem",
            "32G",
            "--io",
            "1",
            "--placement",
            "any",
            "--",
            "true",
        ])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));

    let received = receive_all(&receiver);
    let span = &spans(&received)[0];
    let attribute = |key: &str| {
        span.attributes
            .iter()
            .find(|attribute| attribute.key == key)
            .map(|attribute| &attribute.value)
    };
    assert_eq!(int_value(attribute("mj.expected.cpus").unwrap()), Some(16));
    assert_eq!(
        int_value(attribute("mj.expected.memory_bytes").unwrap()),
        Some(32 * 1024 * 1024 * 1024)
    );
    assert_eq!(int_value(attribute("mj.expected.io").unwrap()), Some(1));
    assert_eq!(
        text(attribute("mj.expected.placement").unwrap()),
        Some("any")
    );

    let runs = metrics(&received)
        .into_iter()
        .find(|metric| metric.name == "mj.command.runs")
        .unwrap();
    let Some(metric::Data::Sum(sum)) = runs.data else {
        panic!("mj.command.runs is not a sum");
    };
    let mut label_keys: Vec<&str> = sum.data_points[0]
        .attributes
        .iter()
        .map(|attribute| attribute.key.as_str())
        .collect();
    label_keys.sort_unstable();
    assert_eq!(
        label_keys,
        vec!["agent", "exit_class", "host", "name", "user"]
    );

    // Omitting sizing flags keeps full backwards compatibility with no expected attributes.
    let status = mj(&url, state.path())
        .args(["--name", "unsized-build", "--", "true"])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));

    let received = receive_all(&receiver);
    let span = &spans(&received)[0];
    assert!(
        span.attributes
            .iter()
            .all(|attribute| !attribute.key.starts_with("mj.expected."))
    );
}
