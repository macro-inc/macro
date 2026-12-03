//! W3C trace context carried through the arrivals outbox, so the relay and
//! the agent's handling stay in the trace of the delivery that noticed the
//! mail. Without a global propagator, or outside any span, nothing is
//! carried. Same shape as `email::trace_context`.

use opentelemetry::propagation::Extractor;
#[cfg(any(feature = "inbound", feature = "outbound"))]
use opentelemetry::propagation::Injector;
use opentelemetry::trace::TraceContextExt as _;
#[cfg(any(feature = "inbound", feature = "outbound"))]
use std::collections::HashMap;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

const TRACEPARENT: &str = "traceparent";

/// Only the adapters (the webhook route, the broker) read the current context.
#[cfg(any(feature = "inbound", feature = "outbound"))]
struct Carrier<'a>(&'a mut HashMap<String, String>);

#[cfg(any(feature = "inbound", feature = "outbound"))]
impl Injector for Carrier<'_> {
    fn set(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }
}

struct Single<'a>(&'a str);

impl Extractor for Single<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        (key == TRACEPARENT).then_some(self.0)
    }

    fn keys(&self) -> Vec<&str> {
        vec![TRACEPARENT]
    }
}

/// The current span's `traceparent`, when it has a valid trace context.
#[cfg(any(feature = "inbound", feature = "outbound"))]
pub fn current() -> Option<String> {
    let context = tracing::Span::current().context();
    if !context.span().span_context().is_valid() {
        return None;
    }
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut Carrier(&mut carrier));
    });
    carrier.remove(TRACEPARENT)
}

/// Make `span` a child of the span named by `traceparent`. Missing or
/// malformed context leaves the span where it is.
pub fn adopt(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(traceparent) = traceparent else {
        return;
    };
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &Single(traceparent))
    });
    if context.span().span_context().is_valid() {
        let _ = span.set_parent(context);
    }
}
