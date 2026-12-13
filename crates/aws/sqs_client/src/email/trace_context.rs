//! Optional W3C context for email backfill jobs, including retries and fan-out,
//! and for Gmail inbox sync and operation notifications.

use opentelemetry::trace::TraceContextExt as _;
use std::collections::HashMap;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

/// SQS string attribute carrying a W3C traceparent. Older workers ignore it.
pub const ATTRIBUTE: &str = "traceparent";

/// SQS string attribute carrying the W3C traceparent of a bulk fan-out's
/// producer. Its consumer starts a trace of its own and links to the producer
/// ([`link`]): parenting thousands of deliveries on one span made a trace
/// larger than Tempo keeps. Older workers ignore it.
pub const LINK_ATTRIBUTE: &str = "tracelink";

/// Capture only valid tracing context from the current operation.
pub fn current() -> Option<String> {
    let context = tracing::Span::current().context();
    if !context.span().span_context().is_valid() {
        return None;
    }
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut carrier);
    });
    carrier.remove(ATTRIBUTE)
}

/// Parents `span` on persisted context. Call it before `span` is first
/// entered: an entered span keeps the parent it started with. Missing or
/// malformed context leaves legacy jobs unaffected.
pub fn adopt(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(traceparent) = traceparent else {
        return;
    };
    let carrier = HashMap::from([(ATTRIBUTE.to_owned(), traceparent.to_owned())]);
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &carrier)
    });
    if context.span().span_context().is_valid() {
        let _ = span.set_parent(context);
    }
}

/// Links `span` to the producer of a bulk fan-out, keeping its own parent.
/// Missing or malformed context is ignored.
pub fn link(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(traceparent) = traceparent else {
        return;
    };
    let carrier = HashMap::from([(ATTRIBUTE.to_owned(), traceparent.to_owned())]);
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &carrier)
    });
    let producer = context.span().span_context().clone();
    if producer.is_valid() {
        span.add_link(producer);
    }
}

pub(crate) fn attribute() -> Option<aws_sdk_sqs::types::MessageAttributeValue> {
    current().and_then(|value| {
        aws_sdk_sqs::types::MessageAttributeValue::builder()
            .data_type("String")
            .string_value(value)
            .build()
            .ok()
    })
}
