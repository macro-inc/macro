use super::*;
use axum::{Router, body::Body, routing::get};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};
use tower::ServiceExt;
use tower_http::trace::{MakeSpan, OnFailure, OnResponse};
use tracing::{
    Level,
    field::{Field, Visit},
    subscriber::{set_default, with_default},
};

#[derive(Default)]
struct CapturedTracing {
    event_levels: Mutex<Vec<Level>>,
    warning_fields: Mutex<Vec<HashMap<String, String>>>,
    debug_fields: Mutex<Vec<HashMap<String, String>>>,
    span_level: Mutex<Option<Level>>,
    span_target: Mutex<Option<String>>,
    declared_span_fields: Mutex<HashSet<String>>,
    initial_span_fields: Mutex<HashMap<String, String>>,
    recorded_span_fields: Mutex<HashMap<String, String>>,
}

impl CapturedTracing {
    fn event_count(&self, level: Level) -> usize {
        self.event_levels
            .lock()
            .unwrap()
            .iter()
            .filter(|event_level| **event_level == level)
            .count()
    }
}

struct FieldCapture<'a>(&'a mut HashMap<String, String>);

impl Visit for FieldCapture<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

struct TracingCapture {
    captured: Arc<CapturedTracing>,
}

impl TracingCapture {
    fn new() -> (Self, Arc<CapturedTracing>) {
        let captured = Arc::new(CapturedTracing::default());
        (
            Self {
                captured: captured.clone(),
            },
            captured,
        )
    }
}

impl tracing::Subscriber for TracingCapture {
    fn enabled(&self, _metadata: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attrs: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        *self.captured.span_level.lock().unwrap() = Some(*attrs.metadata().level());
        *self.captured.span_target.lock().unwrap() = Some(attrs.metadata().target().to_owned());
        *self.captured.declared_span_fields.lock().unwrap() = attrs
            .metadata()
            .fields()
            .iter()
            .map(|field| field.name().to_owned())
            .collect();
        attrs.record(&mut FieldCapture(
            &mut self.captured.initial_span_fields.lock().unwrap(),
        ));
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        values.record(&mut FieldCapture(
            &mut self.captured.recorded_span_fields.lock().unwrap(),
        ));
    }

    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        self.captured
            .event_levels
            .lock()
            .unwrap()
            .push(*event.metadata().level());
        if *event.metadata().level() == Level::WARN {
            let mut fields = HashMap::new();
            event.record(&mut FieldCapture(&mut fields));
            self.captured.warning_fields.lock().unwrap().push(fields);
        } else if *event.metadata().level() == Level::DEBUG {
            let mut fields = HashMap::new();
            event.record(&mut FieldCapture(&mut fields));
            self.captured.debug_fields.lock().unwrap().push(fields);
        }
    }

    fn enter(&self, _span: &tracing::span::Id) {}

    fn exit(&self, _span: &tracing::span::Id) {}
}

#[test]
fn request_span_uses_info_and_safe_structured_fields() {
    let (subscriber, captured) = TracingCapture::new();

    with_default(subscriber, || {
        let request = Request::builder()
            .method("POST")
            .uri("/documents/123?access_token=secret")
            .header("authorization", "Bearer secret")
            .header("x-request-id", "request-42")
            .body(())
            .unwrap();
        let mut make_span = MakeHttpRequestSpan;
        let _span = make_span.make_span(&request);
    });

    assert_eq!(*captured.span_level.lock().unwrap(), Some(Level::INFO));
    assert_eq!(
        captured.span_target.lock().unwrap().as_deref(),
        Some(HTTP_REQUEST_SPAN_TARGET)
    );

    let declared_fields = captured.declared_span_fields.lock().unwrap();
    assert!(declared_fields.contains("http.request.method"));
    assert!(declared_fields.contains("http.route"));
    assert!(declared_fields.contains("url.path"));
    assert!(declared_fields.contains("request.id"));
    assert!(declared_fields.contains("http.response.status_code"));
    assert!(declared_fields.contains("latency_ms"));
    assert!(!declared_fields.contains("headers"));
    drop(declared_fields);

    let fields = captured.initial_span_fields.lock().unwrap();
    assert_eq!(fields.get("http.request.method").unwrap(), "POST");
    assert_eq!(fields.get("url.path").unwrap(), "\"/documents/123\"");
    assert_eq!(fields.get("request.id").unwrap(), "\"request-42\"");
    assert!(fields.values().all(|value| !value.contains("secret")));
}

#[tokio::test]
async fn request_span_records_the_matched_route() {
    let (subscriber, captured) = TracingCapture::new();
    let _guard = set_default(subscriber);
    let app = Router::new()
        .route("/documents/{id}", get(|| async {}))
        .layer(MacroRequestIdAndTracingLayer::new(Duration::from_millis(200)).into_inner());

    app.oneshot(
        Request::builder()
            .uri("/documents/123")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();

    assert_eq!(
        captured
            .recorded_span_fields
            .lock()
            .unwrap()
            .get("http.route")
            .unwrap(),
        "\"/documents/{id}\""
    );
}

#[test]
fn successful_response_records_telemetry_without_completion_event() {
    let (subscriber, captured) = TracingCapture::new();

    with_default(subscriber, || {
        let request = Request::builder().uri("/documents").body(()).unwrap();
        let span = MakeHttpRequestSpan.make_span(&request);
        let response = Response::builder().status(204).body(()).unwrap();
        CustomOnResponse::new_with_threshold(Duration::from_millis(200)).on_response(
            &response,
            Duration::from_millis(50),
            &span,
        );
    });

    assert!(captured.event_levels.lock().unwrap().is_empty());
    let fields = captured.recorded_span_fields.lock().unwrap();
    assert_eq!(fields.get("http.response.status_code").unwrap(), "204");
    assert_eq!(fields.get("latency_ms").unwrap(), "50");
}

#[test]
fn slow_response_emits_one_warning() {
    let (subscriber, captured) = TracingCapture::new();

    with_default(subscriber, || {
        let request = Request::builder().uri("/documents").body(()).unwrap();
        let span = MakeHttpRequestSpan.make_span(&request);
        let response = Response::builder().status(200).body(()).unwrap();
        CustomOnResponse::new_with_threshold(Duration::from_millis(200)).on_response(
            &response,
            Duration::from_millis(200),
            &span,
        );
    });

    assert_eq!(captured.event_count(Level::WARN), 1);
    assert_eq!(captured.event_count(Level::INFO), 0);
    assert_eq!(captured.event_count(Level::ERROR), 0);
}

#[test]
fn server_error_emits_only_failure_event() {
    let (subscriber, captured) = TracingCapture::new();

    with_default(subscriber, || {
        let request = Request::builder().uri("/documents").body(()).unwrap();
        let span = MakeHttpRequestSpan.make_span(&request);
        let response = Response::builder().status(500).body(()).unwrap();
        let latency = Duration::from_millis(300);

        CustomOnResponse::new_with_threshold(Duration::from_millis(200))
            .on_response(&response, latency, &span);
        CustomOnFailure.on_failure("Status code: 500", latency, &span);
    });

    assert_eq!(captured.event_count(Level::ERROR), 1);
    assert_eq!(captured.event_count(Level::WARN), 0);
    assert_eq!(captured.event_count(Level::INFO), 0);

    let fields = captured.recorded_span_fields.lock().unwrap();
    assert_eq!(fields.get("http.response.status_code").unwrap(), "500");
    assert_eq!(fields.get("latency_ms").unwrap(), "300");
    assert_eq!(fields.get("otel.status_code").unwrap(), "\"ERROR\"");
}

#[tokio::test(start_paused = true)]
async fn starvation_detector_warns_when_runtime_blocked() {
    let (subscriber, captured) = TracingCapture::new();
    let _guard = set_default(subscriber);

    spawn_starvation_detector(Duration::from_millis(10));

    // Poll the detector so it consumes its immediate tick and starts waiting.
    tokio::task::yield_now().await;
    assert_eq!(captured.event_count(Level::WARN), 0);

    // Jump past multiple ticks without polling the detector in between. Unlike
    // real sleeps, this models exactly one stalled interval regardless of CI load.
    tokio::time::advance(Duration::from_millis(150)).await;
    tokio::task::yield_now().await;

    assert_eq!(captured.event_count(Level::WARN), 1);
    {
        let warnings = captured.warning_fields.lock().unwrap();
        let fields = &warnings[0];
        assert_eq!(fields.get("expected_ms").unwrap(), "10");
        assert_eq!(fields.get("actual_ms").unwrap(), "150");
        assert_eq!(fields.get("delay_ms").unwrap(), "140");
        let schedstat = crate::thread_cpu::ThreadCpuSample::take().is_some();
        assert_eq!(fields.contains_key("cpu_wait_ms"), schedstat);
        assert_eq!(fields.contains_key("cpu_run_ms"), schedstat);
    }

    // The next on-time tick must not emit another starvation warning.
    tokio::time::advance(Duration::from_millis(10)).await;
    tokio::task::yield_now().await;
    assert_eq!(captured.event_count(Level::WARN), 1);
}

/// agent-harness-service builds several routers in one process; each builds
/// the tracing layer, and a late tick must still warn once.
#[tokio::test(start_paused = true)]
async fn starvation_detector_runs_once_per_runtime() {
    let (subscriber, captured) = TracingCapture::new();
    let _guard = set_default(subscriber);

    spawn_starvation_detector(Duration::from_millis(10));
    spawn_starvation_detector(Duration::from_millis(10));
    tokio::task::yield_now().await;

    tokio::time::advance(Duration::from_millis(150)).await;
    tokio::task::yield_now().await;

    assert_eq!(captured.event_count(Level::WARN), 1);
}

#[test]
fn header_extractor_extracts_w3c_traceparent() {
    let propagator = opentelemetry_sdk::propagation::TraceContextPropagator::new();
    let mut headers = http::HeaderMap::new();
    headers.insert(
        "traceparent",
        "00-5b8aa5a2d2c872e8321cf37308d69df2-051581bf3cb55c13-01"
            .parse()
            .unwrap(),
    );

    let cx = opentelemetry::propagation::TextMapPropagator::extract(
        &propagator,
        &opentelemetry_http::HeaderExtractor(&headers),
    );

    let span_context = cx.span().span_context().clone();
    assert!(span_context.is_valid());
    assert!(span_context.is_remote());
    assert_eq!(
        span_context.trace_id().to_string(),
        "5b8aa5a2d2c872e8321cf37308d69df2"
    );
    assert_eq!(span_context.span_id().to_string(), "051581bf3cb55c13");
}

#[test]
fn request_span_adopts_remote_traceparent() {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    // Provider with no exporter: spans are created (so parentage is real) but
    // never shipped anywhere.
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    with_default(subscriber, || {
        let request = http::Request::builder()
            .uri("/test")
            .header(
                "traceparent",
                "00-5b8aa5a2d2c872e8321cf37308d69df2-051581bf3cb55c13-01",
            )
            .body(())
            .unwrap();

        let span = MakeSpanWithRemoteParent.make_span(&request);
        let trace_id = span.context().span().span_context().trace_id();
        assert_eq!(
            trace_id.to_string(),
            "5b8aa5a2d2c872e8321cf37308d69df2",
            "request span should continue the remote trace"
        );
    });
}

#[test]
fn handler_span_adopts_remote_traceparent() {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    with_default(subscriber, || {
        let mut headers = http::HeaderMap::new();
        headers.insert(
            "traceparent",
            http::HeaderValue::from_static(
                "00-5b8aa5a2d2c872e8321cf37308d69df2-051581bf3cb55c13-01",
            ),
        );
        let span = tracing::info_span!("handler.work");
        adopt_remote_parent(&span, &headers);
        assert_eq!(
            span.context().span().span_context().trace_id().to_string(),
            "5b8aa5a2d2c872e8321cf37308d69df2",
            "a handler's own span should continue the remote trace"
        );
    });
}

#[test]
fn request_span_without_traceparent_stays_root() {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt;

    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    with_default(subscriber, || {
        let request = http::Request::builder().uri("/test").body(()).unwrap();
        let span = MakeSpanWithRemoteParent.make_span(&request);
        let trace_id = span.context().span().span_context().trace_id();
        assert_ne!(
            trace_id.to_string(),
            "5b8aa5a2d2c872e8321cf37308d69df2",
            "no traceparent should mean a fresh trace"
        );
    });
}

#[test]
fn inject_trace_headers_emits_current_span_traceparent() {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    with_default(subscriber, || {
        let span = tracing::info_span!("outbound_call");
        let _guard = span.enter();

        let mut headers = http::HeaderMap::new();
        inject_trace_headers(&mut headers);
        let traceparent = headers
            .get("traceparent")
            .expect("traceparent header should be injected inside a span")
            .to_str()
            .unwrap();
        let trace_id = span.context().span().span_context().trace_id().to_string();
        assert!(
            traceparent.contains(&trace_id),
            "traceparent {traceparent} should carry the current trace id {trace_id}"
        );
    });
}

#[test]
fn inject_trace_headers_is_a_noop_outside_a_span() {
    let mut headers = http::HeaderMap::new();
    inject_trace_headers(&mut headers);
    assert!(headers.get("traceparent").is_none());
}

#[tokio::test]
async fn starvation_detector_does_not_warn_within_grace_period() {
    tokio::time::pause();

    let (subscriber, captured) = TracingCapture::new();
    let _guard = set_default(subscriber);

    spawn_starvation_detector(Duration::from_millis(50));

    // Let the detector initialize and consume its first tick
    tokio::task::yield_now().await;

    // Advance time by interval + 4ms, within the 5ms grace period
    tokio::time::advance(Duration::from_millis(54)).await;
    tokio::task::yield_now().await;

    assert_eq!(captured.event_count(Level::WARN), 0);
}

/// Production logged ~232k starvation WARNs a day at a 5 ms threshold, mostly
/// 7-41 ms delays with no CPU wait. Those must log at DEBUG, not WARN.
#[tokio::test(start_paused = true)]
async fn starvation_detector_logs_short_delays_at_debug_not_warn() {
    let (subscriber, captured) = TracingCapture::new();
    let _guard = set_default(subscriber);

    spawn_starvation_detector(Duration::from_millis(250));
    tokio::task::yield_now().await;

    // 99 ms late: below the 100 ms WARN threshold.
    tokio::time::advance(Duration::from_millis(349)).await;
    tokio::task::yield_now().await;

    assert_eq!(captured.event_count(Level::WARN), 0);
    let debugs = captured.debug_fields.lock().unwrap();
    let starvation: Vec<_> = debugs
        .iter()
        .filter(|fields| {
            fields.get("message").map(String::as_str) == Some("tokio runtime starvation detected")
        })
        .collect();
    assert_eq!(starvation.len(), 1);
    assert_eq!(starvation[0].get("delay_ms").unwrap(), "99");
}

#[test]
fn tick_delay_severity_warns_from_100ms() {
    for (delay_ms, severity) in [
        (0, TickDelaySeverity::OnTime),
        (5, TickDelaySeverity::OnTime),
        (6, TickDelaySeverity::Debug),
        (41, TickDelaySeverity::Debug),
        (99, TickDelaySeverity::Debug),
        (100, TickDelaySeverity::Warn),
        (1_153, TickDelaySeverity::Warn),
    ] {
        assert_eq!(
            TickDelaySeverity::of(Duration::from_millis(delay_ms)),
            severity,
            "{delay_ms} ms"
        );
    }
}

#[test]
fn current_trace_id_is_the_current_spans_and_none_outside_a_trace() {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt;

    assert_eq!(current_trace_id(), None);
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    with_default(subscriber, || {
        let span = tracing::info_span!("generation");
        let _guard = span.enter();
        let trace_id = span.context().span().span_context().trace_id().to_string();
        assert_eq!(current_trace_id(), Some(trace_id));
    });
}

#[tokio::test]
async fn request_span_keeps_credential_and_personal_path_params_out_of_url_path() {
    for (route, uri, expected) in [
        (
            "/session/login/{session_code}",
            "/session/login/fake-session-code",
            "/session/login/{session_code}",
        ),
        (
            "/oauth/passwordless/{code}",
            "/oauth/passwordless/fake-login-code?email=a",
            "/oauth/passwordless/{code}",
        ),
        (
            "/meetings/join/{token}/participants",
            "/meetings/join/fake-join-token/participants",
            "/meetings/join/{token}/participants",
        ),
        (
            "/internal/recent_messages/{user_id}",
            "/internal/recent_messages/macro%7Cfake-user%40example.com?days=30",
            "/internal/recent_messages/{user_id}",
        ),
        (
            "/teammates/{agent_user_id}/people/{person_key}",
            "/teammates/macro%7Cfake-agent%40agents.example.com/people/fake-0123456789ab",
            "/teammates/{agent_user_id}/people/{person_key}",
        ),
        // Other path params stay searchable.
        (
            "/documents/{id}/session/{session_code}",
            "/documents/doc-1/session/fake-session-code",
            "/documents/doc-1/session/{session_code}",
        ),
    ] {
        let (subscriber, captured) = TracingCapture::new();
        let _guard = set_default(subscriber);
        tracing::callsite::rebuild_interest_cache();
        let inner = Router::new()
            .route(route, get(|| async {}))
            .layer(MacroRequestIdAndTracingLayer::new(Duration::from_millis(200)).into_inner());
        // The gateway mounts every service under a prefix as well as at root.
        let app = Router::new().merge(inner.clone()).nest("/auth", inner);

        for prefix in ["", "/auth"] {
            app.clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("{prefix}{uri}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();

            // A nested router sees the path without its prefix.
            let fields = captured.initial_span_fields.lock().unwrap().clone();
            assert_eq!(
                fields.get("url.path").unwrap(),
                &format!("\"{expected}\""),
                "{prefix}{uri}"
            );
            assert!(
                fields.values().all(|value| !value.contains("fake-")),
                "{fields:?}"
            );
        }
    }
}
