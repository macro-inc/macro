//! W3C trace context across hops: carried in ACP's extensible `_meta` object,
//! in an MCP request's `_meta`, and stored as a `traceparent` string beside
//! durable work (a queued effect, a logged event) for whoever picks it up.
//!
//! Only context is transported: content capture and GenAI span ownership stay
//! with the session actor. Runtimes that do not understand these keys ignore
//! them.

#[cfg(test)]
mod test;

use std::collections::HashMap;

use opentelemetry::propagation::{Extractor, Injector};
use opentelemetry::trace::TraceContextExt as _;
use serde_json::{Map, Value};
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

const TRACE_CONTEXT: &str = "macro.dev/trace-context";

struct Carrier<'a>(&'a Map<String, Value>);

impl Extractor for Carrier<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key)?.as_str()
    }

    fn keys(&self) -> Vec<&str> {
        self.0.keys().map(String::as_str).collect()
    }
}

struct CarrierMut<'a>(&'a mut Map<String, Value>);

impl Injector for CarrierMut<'_> {
    fn set(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), Value::String(value));
    }
}

/// Replace our trace-context metadata with `span`'s context, preserving all
/// other ACP metadata. A disabled span clears any stale context in our key.
pub fn inject(span: &tracing::Span, meta: &mut Map<String, Value>) {
    meta.remove(TRACE_CONTEXT);
    let context = span.context();
    if !context.span().span_context().is_valid() {
        return;
    }
    let mut carrier = Map::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut CarrierMut(&mut carrier));
    });
    if !carrier.is_empty() {
        meta.insert(TRACE_CONTEXT.to_owned(), Value::Object(carrier));
    }
}

/// Parent runtime work under the invocation that sent its ACP prompt. Missing
/// or malformed context is ignored; unrelated ambient context is never used
/// as an extraction fallback.
pub fn set_parent(span: &tracing::Span, meta: Option<&Map<String, Value>>) {
    let Some(carrier) = meta.and_then(|meta| meta.get(TRACE_CONTEXT)?.as_object()) else {
        return;
    };
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &Carrier(carrier))
    });
    if context.span().span_context().is_valid() {
        let _ = span.set_parent(context);
    }
}

/// The keys SEP-414 reserves in an MCP request's `_meta` for W3C context.
const MCP_TRACE_KEYS: [&str; 2] = ["traceparent", "tracestate"];

/// Set to `true` in an MCP request's `_meta` by a caller whose content is
/// withheld from traces ([`crate::withhold_content`]), so the server that
/// runs the tool withholds its content too.
const MCP_WITHHOLD_CONTENT: &str = "macro.dev/withhold-content";

/// Put `span`'s context in an MCP request's `_meta` under the keys SEP-414
/// reserves (`traceparent`, `tracestate`), keeping every other key. A
/// disabled span clears stale context. A caller inside
/// [`crate::withhold_content`] also marks the request withheld
/// ([`mcp_withholds_content`]); any other caller clears the mark.
pub fn inject_mcp(span: &tracing::Span, meta: &mut Map<String, Value>) {
    for key in MCP_TRACE_KEYS {
        meta.remove(key);
    }
    meta.remove(MCP_WITHHOLD_CONTENT);
    if crate::content_withheld() {
        meta.insert(MCP_WITHHOLD_CONTENT.to_owned(), Value::Bool(true));
    }
    let context = span.context();
    if !context.span().span_context().is_valid() {
        return;
    }
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut CarrierMut(meta));
    });
}

/// Whether an MCP request's `_meta` says its caller withholds content from
/// traces ([`inject_mcp`]): the server then runs the tool inside
/// [`crate::withhold_content`]. A caller can only ask for less on traces.
pub fn mcp_withholds_content(meta: &Map<String, Value>) -> bool {
    meta.get(MCP_WITHHOLD_CONTENT)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Parent an MCP server's handling of a request under the caller that sent
/// it, from the request's `_meta` (SEP-414). Missing or malformed context is
/// ignored.
pub fn set_parent_from_mcp(span: &tracing::Span, meta: &Map<String, Value>) {
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &Carrier(meta))
    });
    if context.span().span_context().is_valid() {
        let _ = span.set_parent(context);
    }
}

/// Link asynchronous delivery to a producing span without replacing the
/// delivery worker's parent. Missing or invalid contexts are ignored.
pub fn link(span: &tracing::Span, meta: Option<&Map<String, Value>>) {
    let Some(carrier) = meta.and_then(|meta| meta.get(TRACE_CONTEXT)?.as_object()) else {
        return;
    };
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &Carrier(carrier))
    });
    let producer = context.span().span_context().clone();
    if producer.is_valid() {
        span.add_link(producer);
    }
}

/// The current span's W3C `traceparent`, to store beside durable work;
/// absent when no tracing provider is enabled.
pub fn traceparent() -> Option<String> {
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&tracing::Span::current().context(), &mut carrier)
    });
    carrier.remove("traceparent")
}

/// Parent `span` on a stored `traceparent` ([`traceparent`]). Call it before
/// the span is entered; a span already running links to it instead. Missing
/// or malformed context is ignored.
pub fn attach(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(traceparent) = traceparent else {
        return;
    };
    let carrier = HashMap::from([("traceparent".to_owned(), traceparent.to_owned())]);
    let parent = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &carrier)
    });
    let origin = parent.span().span_context().clone();
    if !origin.is_valid() {
        return;
    }
    if span.set_parent(parent).is_err() {
        span.add_link(origin);
    }
}
