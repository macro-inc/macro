use super::*;

/// A header a `Connection` header names is that connection's, so it doesn't
/// cross the forwarder, nor do the fixed hop-by-hop headers or a mark or
/// trace context the program set.
#[test]
fn only_end_to_end_headers_cross_the_forwarder() {
    let mut headers = HeaderMap::new();
    headers.append("connection", HeaderValue::from_static("keep-alive, X-Hop"));
    headers.append("x-hop", HeaderValue::from_static("local"));
    headers.append("keep-alive", HeaderValue::from_static("timeout=5"));
    headers.append("x-macro-code-execution", HeaderValue::from_static("0"));
    headers.append(
        "traceparent",
        HeaderValue::from_static("00-forged-forged-01"),
    );
    headers.append("authorization", HeaderValue::from_static("Bearer token"));
    headers.append("content-type", HeaderValue::from_static("application/json"));
    let kept = end_to_end(&headers);
    let names: Vec<&str> = kept.keys().map(HeaderName::as_str).collect();
    assert_eq!(names, ["authorization", "content-type"]);
}

/// A forwarded request carries the run's trace context, set here from the
/// run's span, not from anything the program sent, and the mark.
#[tokio::test]
async fn a_forwarded_request_carries_the_runs_trace_and_mark() {
    use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tracing_subscriber::layer::SubscriberExt as _;
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _guard = tracing::subscriber::set_default(subscriber);

    let upstream = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let host = format!("http://{}", upstream.local_addr().unwrap());
    let received = tokio::spawn(async move {
        let (mut stream, _) = upstream.accept().await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0; 1];
            stream.read_exact(&mut byte).await.unwrap();
            head.push(byte[0]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        String::from_utf8(head).unwrap().to_ascii_lowercase()
    });
    let run = tracing::info_span!("code_execution.process");
    let trace_id = run.context().span().span_context().trace_id();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let hosts = BTreeMap::from([("cognition".to_owned(), host)]);
    let egress = run.in_scope(|| {
        RunEgress::start(
            EgressListener::Tcp(listener),
            reqwest::Client::new(),
            &hosts,
            run_context(),
        )
    });
    let forwarder = RunEgress::hosts_at(&address, &hosts);
    let response = reqwest::Client::new()
        .get(format!("{}/decisions", forwarder["cognition"]))
        .header("traceparent", "00-forged-forged-01")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let request = received.await.unwrap();
    assert!(request.starts_with("get /decisions "), "{request}");
    assert!(
        request.contains(&format!("traceparent: 00-{trace_id}-")),
        "{request}"
    );
    assert!(!request.contains("forged"), "{request}");
    assert!(
        request.contains("x-macro-code-execution: 1\r\n"),
        "{request}"
    );
    egress.stop().await;
}
