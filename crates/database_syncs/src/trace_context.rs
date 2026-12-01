//! W3C trace context kept with a sync when something makes it due, so the
//! run that follows links to the request that asked for it. A run may serve
//! several such requests, so it links to the last one rather than joining
//! its trace.

use std::collections::HashMap;

use opentelemetry::trace::TraceContextExt as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

/// The carrier key of a W3C traceparent.
const TRACEPARENT: &str = "traceparent";

/// The current span's traceparent, when it has a valid context.
#[cfg_attr(
    not(feature = "postgres"),
    expect(dead_code, reason = "only the Postgres repository stores it")
)]
pub(crate) fn current() -> Option<String> {
    let context = tracing::Span::current().context();
    if !context.span().span_context().is_valid() {
        return None;
    }
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut carrier);
    });
    carrier.remove(TRACEPARENT)
}

/// Link `span` to the span `traceparent` names. A missing or invalid one
/// leaves `span` as it is.
pub(crate) fn link(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(traceparent) = traceparent else {
        return;
    };
    let carrier = HashMap::from([(TRACEPARENT.to_owned(), traceparent.to_owned())]);
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &carrier)
    });
    let linked = context.span().span_context().clone();
    if linked.is_valid() {
        span.add_link(linked);
    }
}
