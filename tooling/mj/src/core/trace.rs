//! W3C trace context. A run joins the trace in `TRACEPARENT` when there is
//! one (a recipe that calls recipes, or a caller that traces itself) and
//! passes its own span on to the command the same way.

use std::fmt::Write;

pub use local_telemetry_config::{TRACEPARENT_ENV, TraceParent, parse_traceparent};

/// Random bytes for a new trace id (16) and span id (8).
pub type RandomIds = [u8; 24];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanContext {
    /// 32 lowercase hex digits.
    pub trace_id: String,
    /// 16 lowercase hex digits.
    pub span_id: String,
    pub parent_span_id: Option<String>,
}

impl SpanContext {
    /// A new span: a child of `traceparent` when it is valid, else the root
    /// of a new trace. `random` supplies the new ids.
    pub fn start(traceparent: Option<&str>, random: &RandomIds) -> SpanContext {
        let span_id = hex(&random[16..]);

        match traceparent.and_then(parse_traceparent) {
            Some(TraceParent {
                trace_id,
                span_id: parent_span_id,
            }) => SpanContext {
                trace_id,
                span_id,
                parent_span_id: Some(parent_span_id),
            },
            None => SpanContext {
                trace_id: hex(&random[..16]),
                span_id,
                parent_span_id: None,
            },
        }
    }

    /// `TRACEPARENT` for the command, naming this span as its parent.
    pub fn traceparent(&self) -> String {
        format!("00-{}-{}-01", self.trace_id, self.span_id)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

#[cfg(test)]
mod test;
