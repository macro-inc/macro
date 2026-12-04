//! OTLP/HTTP JSON encoding (the protobuf JSON mapping of
//! `opentelemetry/proto/{trace,metrics}/v1`).
//!
//! mj builds the few messages it sends with `serde_json::json!` rather than
//! depending on the generated protobuf types: those pull in prost and tonic,
//! which would multiply the build of a binary every heavy recipe starts.
//! Integers that are 64-bit in the protobuf are strings, as the mapping says.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// `AGGREGATION_TEMPORALITY_DELTA`: each run reports only its own
/// contribution, since a short-lived process has no running total to report.
const DELTA: u8 = 1;
const SPAN_KIND_INTERNAL: u8 = 1;
const STATUS_CODE_OK: u8 = 1;
const STATUS_CODE_ERROR: u8 = 2;

pub const SCOPE_NAME: &str = "mj";

#[derive(Debug, Clone)]
pub enum AttributeValue {
    Text(String),
    Int(i64),
    Double(f64),
    Bool(bool),
    TextList(Vec<String>),
}

pub type Attributes = Vec<(String, AttributeValue)>;

pub fn nanos(time: SystemTime) -> String {
    time.duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default()
        .to_string()
}

pub fn attributes(attributes: &Attributes) -> Value {
    attributes
        .iter()
        .map(|(key, value)| json!({ "key": key, "value": any_value(value) }))
        .collect()
}

fn any_value(value: &AttributeValue) -> Value {
    match value {
        AttributeValue::Text(text) => json!({ "stringValue": text }),
        AttributeValue::Int(number) => json!({ "intValue": number.to_string() }),
        AttributeValue::Double(number) => json!({ "doubleValue": number }),
        AttributeValue::Bool(flag) => json!({ "boolValue": flag }),
        AttributeValue::TextList(items) => json!({
            "arrayValue": { "values": items.iter().map(|item| json!({ "stringValue": item })).collect::<Vec<_>>() }
        }),
    }
}

pub struct Span<'a> {
    pub trace_id: &'a str,
    pub span_id: &'a str,
    pub parent_span_id: Option<&'a str>,
    pub name: String,
    pub start: SystemTime,
    pub end: SystemTime,
    pub attributes: Attributes,
    pub error: Option<String>,
}

/// `ExportTraceServiceRequest` with one span.
pub fn trace_request(resource: &Attributes, span: &Span<'_>) -> Value {
    let status = match &span.error {
        Some(message) => json!({ "code": STATUS_CODE_ERROR, "message": message }),
        None => json!({ "code": STATUS_CODE_OK }),
    };

    let mut encoded = json!({
        "traceId": span.trace_id,
        "spanId": span.span_id,
        "name": span.name,
        "kind": SPAN_KIND_INTERNAL,
        "startTimeUnixNano": nanos(span.start),
        "endTimeUnixNano": nanos(span.end),
        "attributes": attributes(&span.attributes),
        "status": status,
    });
    if let Some(parent) = span.parent_span_id {
        encoded["parentSpanId"] = json!(parent);
    }

    json!({
        "resourceSpans": [{
            "resource": { "attributes": attributes(resource) },
            "scopeSpans": [{
                "scope": { "name": SCOPE_NAME, "version": env!("CARGO_PKG_VERSION") },
                "spans": [encoded],
            }],
        }],
    })
}

/// `ExportMetricsServiceRequest` carrying `metrics`.
pub fn metrics_request(resource: &Attributes, metrics: Vec<Value>) -> Value {
    json!({
        "resourceMetrics": [{
            "resource": { "attributes": attributes(resource) },
            "scopeMetrics": [{
                "scope": { "name": SCOPE_NAME, "version": env!("CARGO_PKG_VERSION") },
                "metrics": metrics,
            }],
        }],
    })
}

pub struct Interval {
    pub start: SystemTime,
    pub end: SystemTime,
}

/// The span a histogram observation links to, so a dashboard can jump from
/// a slow bucket to the run.
pub struct Exemplar<'a> {
    pub trace_id: &'a str,
    pub span_id: &'a str,
}

/// A delta histogram holding one observation.
pub fn histogram(
    name: &str,
    unit: &str,
    bounds: &[f64],
    value: f64,
    attributes_of_point: &Attributes,
    interval: &Interval,
    exemplar: &Exemplar<'_>,
) -> Value {
    let bucket = bounds
        .iter()
        .position(|bound| value <= *bound)
        .unwrap_or(bounds.len());
    let bucket_counts: Vec<String> = (0..=bounds.len())
        .map(|index| if index == bucket { "1" } else { "0" }.to_string())
        .collect();

    json!({
        "name": name,
        "unit": unit,
        "histogram": {
            "aggregationTemporality": DELTA,
            "dataPoints": [{
                "attributes": attributes(attributes_of_point),
                "startTimeUnixNano": nanos(interval.start),
                "timeUnixNano": nanos(interval.end),
                "count": "1",
                "sum": value,
                "min": value,
                "max": value,
                "bucketCounts": bucket_counts,
                "explicitBounds": bounds,
                "exemplars": [{
                    "timeUnixNano": nanos(interval.end),
                    "asDouble": value,
                    "traceId": exemplar.trace_id,
                    "spanId": exemplar.span_id,
                }],
            }],
        },
    })
}

/// A delta, monotonic sum (a counter increment).
pub fn counter(
    name: &str,
    unit: &str,
    value: u64,
    attributes_of_point: &Attributes,
    interval: &Interval,
) -> Value {
    json!({
        "name": name,
        "unit": unit,
        "sum": {
            "aggregationTemporality": DELTA,
            "isMonotonic": true,
            "dataPoints": [{
                "attributes": attributes(attributes_of_point),
                "startTimeUnixNano": nanos(interval.start),
                "timeUnixNano": nanos(interval.end),
                "asInt": value.to_string(),
            }],
        },
    })
}

pub fn gauge(
    name: &str,
    unit: &str,
    value: u64,
    attributes_of_point: &Attributes,
    time: SystemTime,
) -> Value {
    json!({
        "name": name,
        "unit": unit,
        "gauge": {
            "dataPoints": [{
                "attributes": attributes(attributes_of_point),
                "timeUnixNano": nanos(time),
                "asInt": value.to_string(),
            }],
        },
    })
}
