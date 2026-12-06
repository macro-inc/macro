//! Trace context carried across the vendor's redirect: a connect session's
//! `traceparent`, continued by the setup, authorize and callback steps.
//! Through the process's text map propagator, as every Macro service carries
//! W3C context; without one (tests, a run with no exporter) nothing is
//! carried.

use std::collections::HashMap;

use opentelemetry::{Context, global, trace::TraceContextExt as _};
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

/// The current span's context as a W3C `traceparent`, to store with a
/// session or state; `None` when no propagator or tracer is set up.
pub(super) fn current_traceparent() -> Option<String> {
    let mut carrier = HashMap::new();
    global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&tracing::Span::current().context(), &mut carrier);
    });
    carrier.remove("traceparent")
}

/// Puts `span`, before it is entered, in the trace `traceparent` names. A
/// span already started can't change its parent: it links to it instead.
pub(super) fn continue_trace(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(parent) = traceparent.and_then(remote_parent) else {
        return;
    };
    let origin = parent.span().span_context().clone();
    if span.set_parent(parent).is_err() {
        span.add_link(origin);
    }
}

/// Links `span` to the span `traceparent` names: the callback to its
/// authorize step, whose trace it continues.
pub(super) fn link_trace(span: &tracing::Span, traceparent: Option<&str>) {
    if let Some(parent) = traceparent.and_then(remote_parent) {
        span.add_link(parent.span().span_context().clone());
    }
}

/// What `#[tracing::instrument(err)]` logs when a span built by hand ends
/// in an error.
pub(super) fn log_error<T, E: std::fmt::Display>(span: &tracing::Span, result: &Result<T, E>) {
    if let Err(error) = result {
        span.in_scope(|| tracing::error!(error = %error));
    }
}

fn remote_parent(traceparent: &str) -> Option<Context> {
    let carrier = HashMap::from([("traceparent".to_owned(), traceparent.to_owned())]);
    let parent = global::get_text_map_propagator(|propagator| propagator.extract(&carrier));
    parent.span().span_context().is_valid().then_some(parent)
}

#[cfg(test)]
mod test;
