//! An agent teammate's deliveries carry a `traceparent` in the publisher's
//! trace; nobody else's do.

use super::*;
use crate::domain::stream::Resume;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

const SENDER_TRACE: &str = "0af7651916cd43dd8448eb211c80319c";
const SENDER_SPAN: &str = "b7ad6b7169203331";

/// A tracer recording into memory for the current thread, the W3C
/// propagator, and a publisher's sampled span.
fn sender_trace() -> (
    opentelemetry_sdk::trace::InMemorySpanExporter,
    tracing::subscriber::DefaultGuard,
    opentelemetry::Context,
) {
    use opentelemetry::trace::{
        SpanContext, SpanId, TraceContextExt as _, TraceFlags, TraceId, TraceState,
        TracerProvider as _,
    };
    use tracing_subscriber::layer::SubscriberExt as _;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let exporter = opentelemetry_sdk::trace::InMemorySpanExporter::default();
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let guard = tracing::subscriber::set_default(
        tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test"))),
    );
    let sender = opentelemetry::Context::new().with_remote_span_context(SpanContext::new(
        TraceId::from_hex(SENDER_TRACE).expect("trace id"),
        SpanId::from_hex(SENDER_SPAN).expect("span id"),
        TraceFlags::SAMPLED,
        true,
        TraceState::default(),
    ));
    (exporter, guard, sender)
}

/// A live and a resuming stream around one event appended under `sender`;
/// the `traceparent` each delivery carried. `publisher_traced` says whether
/// the broker record carried the publisher's trace.
async fn delivered_traceparents(
    agent: bool,
    sender: opentelemetry::Context,
    publisher_traced: bool,
) -> Vec<Option<String>> {
    let (harness, reader) = flagged();
    if agent {
        harness.team_agents.add(&reader);
    }
    let mut live = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            None,
        )
        .await
        .unwrap();
    let span = tracing::info_span!("events.log.receive");
    let _ = span.set_parent(sender);
    let cursor = harness.next_cursor();
    harness
        .publish_at(
            cursor,
            LogRecord {
                publisher_traced,
                ..doc_event("document.updated")
            },
            span,
        )
        .await;
    let mut resumed = harness
        .open_resuming(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(Resume::Cursor(
                Cursor {
                    ms: cursor.ms - 1,
                    seq: 0,
                }
                .to_string(),
            )),
        )
        .await
        .unwrap();

    let mut traceparents = Vec::new();
    for stream in [&mut live, &mut resumed] {
        match stream.next_now().await {
            Some(StreamItem::Event { traceparent, .. }) => traceparents.push(traceparent),
            other => panic!("expected the event, got {other:?}"),
        }
    }
    traceparents
}

#[tokio::test]
async fn an_agent_teammate_gets_a_deliver_span_in_the_publishers_trace() {
    let (exporter, _guard, sender) = sender_trace();

    let traceparents = delivered_traceparents(true, sender, true).await;

    let delivered: Vec<_> = exporter
        .get_finished_spans()
        .expect("spans")
        .into_iter()
        .filter(|span| span.name == "webhook.stream.deliver")
        .collect();
    assert_eq!(delivered.len(), 2, "one span per delivery");
    for span in &delivered {
        assert_eq!(span.span_context.trace_id().to_string(), SENDER_TRACE);
        let traceparent = format!("00-{SENDER_TRACE}-{}-01", span.span_context.span_id());
        assert!(
            traceparents.contains(&Some(traceparent)),
            "{traceparents:?}"
        );
    }
}

#[tokio::test]
async fn any_other_subscriber_never_gets_the_publishers_trace() {
    let (exporter, _guard, sender) = sender_trace();

    let traceparents = delivered_traceparents(false, sender, true).await;

    assert_eq!(traceparents, vec![None, None]);
    assert!(
        exporter
            .get_finished_spans()
            .expect("spans")
            .iter()
            .all(|span| span.name != "webhook.stream.deliver")
    );
}

/// An entry whose broker record had no publisher trace carries the writer's
/// own context: an agent teammate gets no `traceparent` from it.
#[tokio::test]
async fn an_agent_teammate_gets_no_trace_the_publisher_did_not_send() {
    let (exporter, _guard, writer) = sender_trace();

    let traceparents = delivered_traceparents(true, writer, false).await;

    assert_eq!(traceparents, vec![None, None]);
    assert!(
        exporter
            .get_finished_spans()
            .expect("spans")
            .iter()
            .all(|span| span.name != "webhook.stream.deliver")
    );
}
