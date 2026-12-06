use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
use opentelemetry_sdk::{
    propagation::TraceContextPropagator,
    trace::{InMemorySpanExporter, SdkTracerProvider},
};
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use tracing_subscriber::prelude::*;

use super::{continue_trace, current_traceparent, link_trace};

#[test]
fn a_stored_traceparent_parents_one_span_and_links_another() {
    opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _guard = tracing::subscriber::set_default(subscriber);

    let session = tracing::info_span!("connect.session.create");
    let traceparent = session.in_scope(current_traceparent).unwrap();
    let session_context = session.context().span().span_context().clone();
    drop(session);

    let authorize = tracing::info_span!("connect.authorize");
    continue_trace(&authorize, Some(&traceparent));
    let authorize_context = authorize.context().span().span_context().clone();
    drop(authorize);

    let callback = tracing::info_span!("connect.callback");
    link_trace(&callback, Some(&traceparent));
    drop(callback);

    continue_trace(&tracing::info_span!("bad"), Some("not-a-traceparent"));
    provider.force_flush().unwrap();

    assert_eq!(authorize_context.trace_id(), session_context.trace_id());
    let spans = exporter.get_finished_spans().unwrap();
    let authorize = spans
        .iter()
        .find(|span| span.name == "connect.authorize")
        .unwrap();
    assert_eq!(authorize.parent_span_id, session_context.span_id());
    let callback = spans
        .iter()
        .find(|span| span.name == "connect.callback")
        .unwrap();
    assert_eq!(
        callback
            .links
            .iter()
            .map(|link| link.span_context.span_id())
            .collect::<Vec<_>>(),
        [session_context.span_id()]
    );
}
