//! W3C trace context. A run joins the trace in `TRACEPARENT` when there is
//! one (a recipe that calls recipes, or a caller that traces itself) and
//! passes its own span on to the command the same way.

use std::fmt::Write;

pub const TRACEPARENT_ENV: &str = "TRACEPARENT";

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
            Some((trace_id, parent_span_id)) => SpanContext {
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

/// `00-<trace id>-<parent span id>-<flags>`, with non-zero ids.
pub fn parse_traceparent(text: &str) -> Option<(String, String)> {
    let mut parts = text.trim().split('-');
    let (version, trace_id, span_id, flags) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?);

    let is_hex = |part: &str, length: usize| {
        part.len() == length
            && part
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    let is_zero = |part: &str| part.bytes().all(|byte| byte == b'0');
    let is_valid = parts.next().is_none()
        && is_hex(version, 2)
        && version != "ff"
        && is_hex(trace_id, 32)
        && !is_zero(trace_id)
        && is_hex(span_id, 16)
        && !is_zero(span_id)
        && is_hex(flags, 2);

    is_valid.then(|| (trace_id.to_string(), span_id.to_string()))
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
