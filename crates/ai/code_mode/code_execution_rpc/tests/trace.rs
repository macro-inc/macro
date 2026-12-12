//! One connected trace from the caller's run through the wire to the
//! service's run span: the service's `code_execution.service.run` is a child
//! of the call's `rpc.server` span, which is a child of the caller's
//! `rpc.client` span, all in the caller's trace.
//!
//! A binary of its own: tracing caches callsite interest process-wide, so a
//! test that installs a subscriber shares no process with other tests.

use std::sync::Arc;

use code_execution_environment_core::testing::{RunScript, ScriptedEnvironment};
use code_execution_environment_core::{
    Endpoints, ExecutionEnvironment, ModuleLimits, Priority, Program, RunContext, RunLimits,
    RunRequest, RunToken,
};
use code_execution_rpc::caller::policy;
use code_execution_rpc::client::RemoteEnvironment;
use code_execution_rpc::server::{router, settings};
use futures::StreamExt;
use hyper_util::rt::TokioIo;
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use opentelemetry::trace::{SpanId, SpanKind, TracerProvider as _};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument;
use tracing_subscriber::layer::SubscriberExt as _;

fn request() -> RunRequest {
    RunRequest {
        run_id: uuid::Uuid::now_v7(),
        program: Program {
            source: "export async function main() { return 1; }".to_owned(),
            module: None,
            approved_methods: None,
        },
        context: RunContext {
            token: RunToken::new("token"),
            session_id: None,
            execution_id: None,
            endpoints: Endpoints::default(),
            unattended: None,
        },
        limits: RunLimits {
            deadline: Duration::from_secs(30),
            max_frame_bytes: 1024,
            max_output_bytes: 1024,
            max_result_bytes: 1024,
            max_calls_per_operation: 10,
            max_cpu: None,
            priority: Priority::Attended,
            module: ModuleLimits {
                max_value_bytes: 1024,
                max_calls: 1,
                max_requests: 1,
                max_response_bytes: 1024,
                max_total_response_bytes: 1024,
                request_timeout: Duration::from_secs(1),
            },
        },
    }
}

fn named<'a>(spans: &'a [SpanData], name: &str) -> &'a SpanData {
    spans
        .iter()
        .find(|span| span.name == name)
        .unwrap_or_else(|| panic!("no {name} span in {:?}", names(spans)))
}

/// The call's span of `kind` (named `<service>/<method>`, as OpenTelemetry's
/// RPC conventions ask).
fn call(spans: &[SpanData], kind: SpanKind) -> &SpanData {
    spans
        .iter()
        .find(|span| span.name == RUN_METHOD && span.span_kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} {RUN_METHOD} span in {:?}", names(spans)))
}

const RUN_METHOD: &str = "code_execution.v1.CodeExecutionService/Run";

fn names(spans: &[SpanData]) -> Vec<&str> {
    spans.iter().map(|span| span.name.as_ref()).collect()
}

#[tokio::test]
async fn the_service_run_span_continues_the_callers_trace() {
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let _subscriber = tracing::subscriber::set_default(
        tracing_subscriber::registry()
            .with(tracing_subscriber::filter::LevelFilter::INFO)
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test"))),
    );

    let service = Arc::new(ScriptedEnvironment::new());
    service.push_run(RunScript::succeeds(serde_json::json!(1)));
    let environment: Arc<dyn ExecutionEnvironment> = service;
    let server = router(ServerBuilder::new(settings()), environment, policy())
        .build()
        .await
        .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let tasks = TaskTracker::new();
    let connection = tokio::spawn({
        let tasks = tasks.clone();
        async move {
            server
                .serve_connection_from(
                    server_io,
                    Some(PeerIdentity::new(
                        "spiffe://macro.com/local/agent-harness-service",
                    )),
                    tasks,
                    CancellationToken::new(),
                )
                .await;
        }
    });
    let mut client_io = Some(client_io);
    let channel = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    let remote = RemoteEnvironment::over_channels([channel]);

    let caller = tracing::info_span!("code_execution.run");
    async {
        let frames = remote
            .run(request(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(frames.count().await, 1);
    }
    .instrument(caller)
    .await;

    // Close the connection and wait for every server task, so every span
    // has ended and been exported.
    drop(remote);
    connection.await.unwrap();
    tasks.close();
    tasks.wait().await;

    let spans = exporter.get_finished_spans().unwrap();
    let caller = named(&spans, "code_execution.run");
    let client = call(&spans, SpanKind::Client);
    let server = call(&spans, SpanKind::Server);
    let run = named(&spans, "code_execution.service.run");

    let trace = caller.span_context.trace_id();
    for span in [client, server, run] {
        assert_eq!(span.span_context.trace_id(), trace, "{}", span.name);
    }
    assert_eq!(caller.parent_span_id, SpanId::INVALID);
    assert_eq!(client.parent_span_id, caller.span_context.span_id());
    assert_eq!(server.parent_span_id, client.span_context.span_id());
    assert_eq!(run.parent_span_id, server.span_context.span_id());
}
